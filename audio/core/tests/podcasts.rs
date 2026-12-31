//! Follows podcasts on a server that says what a test tells it to.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{fs, io, thread};

use bathynomos_audio_core::directory::Directory;
use bathynomos_audio_core::podcasts::{Podcast, Podcasts};
use bathynomos_audio_core::server::feeds::{Feeds, Renewal, podcast_of};
use bathynomos_kit::http::{Error, agent};

type Outcome = anyhow::Result<()>;

fn feed(title: &str, moved_to: &str) -> String {
    format!(
        r#"<rss version="2.0"><channel><title>{title}</title>{moved_to}
        <item><guid>one</guid><title>The reef</title><enclosure url="one.mp3"/></item>
        </channel></rss>"#
    )
}

/// Serves the headers and the body that `answer` gives for the head of a request.
fn serve(
    answer: impl Fn(&str) -> (u16, String, String) + Send + 'static,
) -> anyhow::Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}", listener.local_addr()?);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            // A client that leaves early fails its own test.
            let _ = reply(&stream, &answer);
        }
    });
    Ok(address)
}

fn reply(mut stream: &TcpStream, answer: &impl Fn(&str) -> (u16, String, String)) -> Outcome {
    let mut lines = BufReader::new(stream).lines();
    let mut head = String::new();
    while let Some(line) = lines.next().transpose()?.filter(|line| !line.is_empty()) {
        head.push_str(&line.to_ascii_lowercase());
        head.push('\n');
    }
    let (status, headers, body) = answer(&head);
    let length = body.len();
    write!(
        stream,
        "HTTP/1.1 {status} \r\n{headers}Content-Length: {length}\r\nConnection: close\r\n\r\n{body}"
    )?;
    Ok(())
}

#[test]
fn a_podcast_is_found_from_its_page_and_asked_again_only_when_it_changed() -> Outcome {
    let site = serve(|head| {
        let none = String::new;
        if head.starts_with("get / ") {
            let link = r#"<link type="application/rss+xml" href="/shows/tides.xml">"#;
            (200, none(), format!("<html><head>{link}</head></html>"))
        } else if head.contains("if-none-match: \"a\"") {
            (304, none(), none())
        } else {
            (200, "ETag: \"a\"\r\n".to_owned(), feed("Tides", ""))
        }
    })?;
    let mut found = Podcast::find(&agent(), &site)?;
    assert_eq!(found.feed.title, "Tides");
    let sound = found.feed.episodes[0]
        .sound
        .as_ref()
        .map(ToString::to_string);
    assert_eq!(sound, Some(format!("{site}/shows/one.mp3")));
    assert!(!found.renew(&agent())?);
    Ok(())
}

#[test]
fn a_podcast_goes_where_its_feed_says() -> Outcome {
    let new = serve(|_| (200, String::new(), feed("Tides, elsewhere", "")))?;
    let gone = |to: &str| format!("<itunes:new-feed-url>{to}</itunes:new-feed-url>");
    let moved = gone(&format!("{new}/tides.xml"));
    let old = serve(move |_| (200, String::new(), feed("Tides", &moved)))?;
    let mut found = Podcast::find(&agent(), &old)?;
    assert_eq!(found.feed.title, "Tides, elsewhere");
    assert!(!found.renew(&agent())?);

    let lost = gone("http://127.0.0.1:1/");
    let stays = serve(move |_| (200, String::new(), feed("Tides", &lost)))?;
    assert_eq!(Podcast::find(&agent(), &stays)?.feed.title, "Tides");
    Ok(())
}

#[test]
fn the_directories_answer_for_each_other() -> Outcome {
    let fails = serve(|_| (403, String::new(), String::new()))?;
    let find = |apple: &str, fyyd: &str, gpodder: &str, words| {
        Directory::at(apple.to_owned(), fyyd.to_owned(), gpodder.to_owned()).find(words)
    };
    let gpodder = serve(|head| {
        assert!(head.starts_with("get /search.json?q=deep%20sea "));
        let found = r#"[{"url":"https://sea.example","title":"Deep sea","author":null,
            "logo_url":"https://sea.example/a.png"}]"#;
        (200, String::new(), found.to_owned())
    })?;
    let found = find(&fails, &fails, &gpodder, "deep sea")?;
    assert_eq!(found[0].cover.as_deref(), Some("https://sea.example/a.png"));

    let fyyd = serve(|_| {
        let found = r#"{"data":[{"xmlURL":"https://reef.example","title":"Reefs",
            "author":"Ada"}]}"#;
        (200, String::new(), found.to_owned())
    })?;
    let found = find(&fails, &fyyd, &fails, "reefs")?;
    assert_eq!(found[0].author.as_deref(), Some("Ada"));

    let apple = serve(|_| {
        let found = r#"{"resultCount":2,"results":[
            {"collectionName":"Only there","artistName":"Bo"},
            {"feedUrl":"https://kelp.example","collectionName":"Kelp","artistName":"Bo",
            "artworkUrl600":"https://kelp.example/a.png"}]}"#;
        (200, String::new(), found.to_owned())
    })?;
    let found = find(&apple, &fails, &fails, "kelp")?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].address, "https://kelp.example");
    assert!(find(&fails, &fails, &fails, "reefs").is_err());
    Ok(())
}

#[test]
fn a_last_word_that_is_not_quite_the_right_one_hides_nothing() -> Outcome {
    let fails = serve(|_| (500, String::new(), String::new()))?;
    let one = |title: &str| {
        format!(r#"{{"feedUrl":"https://sea.example/{title}","collectionName":"{title}"}}"#)
    };
    let apple = serve(move |head| {
        let found = if head.contains("term=the%20deep%20sea&") {
            let mut found: Vec<_> = (0..29).map(|number| one(&number.to_string())).collect();
            found.push(one("The Deep Sea Tale"));
            found.join(",")
        } else {
            one("Radio")
        };
        (200, String::new(), format!(r#"{{"results":[{found}]}}"#))
    })?;
    let found = Directory::at(apple, fails.clone(), fails).find("the deep sea tales")?;
    let titles: Vec<_> = found.iter().take(3).map(|it| &*it.title).collect();
    assert_eq!(titles, ["The Deep Sea Tale", "Radio", "0"]);
    Ok(())
}

#[test]
fn what_is_new_is_read_from_each_podcast_that_answers() -> Outcome {
    let asked = AtomicUsize::new(0);
    let site = serve(move |head| match head {
        _ if head.starts_with("get /gone ") && asked.fetch_add(1, Ordering::Relaxed) > 0 => {
            (404, String::new(), String::new())
        }
        _ if head.starts_with("get /slow ") && asked.fetch_add(1, Ordering::Relaxed) > 1 => {
            (503, String::new(), String::new())
        }
        _ => (200, String::new(), feed("Tides", "")),
    })?;
    let place = tempfile::tempdir()?;
    let feeds = Feeds::open(place.path().to_owned());
    let mut shelves = Vec::new();
    for name in ["gone", "slow", "tides"] {
        shelves.push(feeds.follow(feeds.find(&format!("{site}/{name}"))?)?);
    }
    let files = || -> io::Result<Vec<_>> {
        let files = fs::read_dir(place.path())?;
        files.map(|it| it?.metadata()?.modified()).collect()
    };
    let before = files()?;
    let renewal = feeds.renew(&feeds.ids());
    assert!(!renewal.is_new);
    let slow = podcast_of(&shelves[1]);
    assert_eq!(renewal.absent, slow.into_iter().collect::<Vec<_>>());
    // Nothing is written for nothing.
    assert_eq!(files()?, before);

    feeds.leave(slow.unwrap_or_default())?;
    assert_eq!(feeds.renew(&renewal.absent), Renewal::default());
    let server = Arc::new(feeds).server();
    let songs = server.songs()?;
    assert_eq!(songs.len(), 2);
    let address = |song: &str| server.address_of(song);
    assert_eq!(address(&songs[0].id), Some(format!("{site}/one.mp3")));
    assert_eq!(address(&format!("{}/one", shelves[1])), None);
    Ok(())
}

#[test]
fn what_is_no_podcast_is_told() -> Outcome {
    let site = serve(|_| (200, String::new(), "<html>Hello</html>".to_owned()))?;
    let found = Podcast::find(&agent(), &site);
    assert!(matches!(found, Err(Error::AnotherServer)));
    Ok(())
}

#[test]
fn the_podcasts_that_are_followed_are_there_the_next_time() -> Outcome {
    let site = serve(|head| {
        let title = if head.contains("/reefs") {
            "reefs"
        } else {
            "Tides"
        };
        (200, String::new(), feed(title, ""))
    })?;
    let place = tempfile::tempdir()?;
    let directory = place.path().join("podcasts");
    let mut podcasts = Podcasts::open(directory.clone());
    let tides = podcasts.follow(Podcast::find(&agent(), &site)?)?;
    let again = Podcast::find(&agent(), &format!("{site}/"))?;
    assert_eq!(podcasts.follow(again)?, tides);
    let reefs = podcasts.follow(Podcast::find(&agent(), &format!("{site}/reefs"))?)?;

    fs::write(directory.join("damaged.json"), "{")?;
    let mut podcasts = Podcasts::open(directory.clone());
    let ids: Vec<_> = podcasts.all().iter().map(|it| it.id).collect();
    assert_eq!(ids, [reefs, tides]);

    let left = podcasts.all()[1].clone();
    podcasts.leave(tides)?;
    podcasts.learn(left)?;
    assert!(podcasts.get(tides).is_none());
    assert_eq!(Podcasts::open(directory).all().len(), 1);
    Ok(())
}
