//! The releases of the applications and of what is built on them, which GitHub keeps:
//! whether one is newer than the version that runs, and its file.

use std::fmt;
use std::str::FromStr;

use serde::Deserialize;

use crate::http;

/// That of the applications. The number of a repository stays when it or its owner is
/// renamed, and an installed application asks there for as long as it is kept.
const APPLICATIONS: u64 = 1_508_327_701;
/// Where a person finds them.
pub const PAGE: &str = "github.com/bathynomos/bathynomos-apps/releases";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

#[derive(Debug, thiserror::Error)]
#[error("this is not the number of a version")]
pub struct NotAVersion;

impl FromStr for Version {
    type Err = NotAVersion;

    fn from_str(text: &str) -> Result<Self, NotAVersion> {
        let numbers = text
            .split('.')
            .map(|number| number.parse().map_err(|_| NotAVersion))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self(numbers.try_into().map_err(|_| NotAVersion)?))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, text: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [major, minor, patch] = self.0;
        write!(text, "{major}.{minor}.{patch}")
    }
}

/// The file of an application for this system, in this version.
fn file(application: &str, version: Version) -> String {
    if cfg!(target_os = "android") {
        format!("{application}-{version}-android.apk")
    } else if cfg!(windows) {
        format!(
            "{application}-{version}-{}-setup.exe",
            std::env::consts::ARCH
        )
    } else {
        format!(
            "{application}-{version}-{}.AppImage",
            std::env::consts::ARCH
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    /// Of its file.
    pub address: String,
    /// In bytes.
    pub size: u64,
    /// Those of the changelog, by its language.
    changelogs: Vec<(String, String)>,
}

impl Release {
    /// Its file is at this address, and has so many bytes.
    pub fn new(version: Version, address: String, size: u64) -> Self {
        Self {
            version,
            address,
            size,
            changelogs: Vec::new(),
        }
    }

    /// The changelog of the version, in this language or else in English.
    pub fn changelog(&self, language: &str) -> http::Result<String> {
        let of = |language| self.changelogs.iter().find(|(name, _)| name == language);
        let (_, address) = of(language)
            .or_else(|| of("en"))
            .ok_or(http::Error::Missing)?;
        let text = http::read_whole(http::agent().get(address).call()?)?;
        Ok(String::from_utf8_lossy(&text).into_owned())
    }
}

#[derive(Deserialize)]
struct Told {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
}

/// The newest release that has a file of the application for this system.
/// `application` is what its files start with.
pub fn newest(application: &str) -> http::Result<Option<Release>> {
    newest_in(APPLICATIONS, |version| file(application, version))
}

/// The newest release of this repository that has the file, whose name tells the version.
pub fn newest_in(
    repository: u64,
    file: impl Fn(Version) -> String,
) -> http::Result<Option<Release>> {
    let address = format!("https://api.github.com/repositories/{repository}/releases?per_page=100");
    let told: Vec<Told> = http::read(http::agent().get(address).call()?)?;
    Ok(newest_of(told, file))
}

fn newest_of(told: Vec<Told>, file: impl Fn(Version) -> String) -> Option<Release> {
    told.into_iter()
        .filter(|release| !release.draft && !release.prerelease)
        .filter_map(|release| {
            let version = release.tag_name.strip_prefix('v')?.parse().ok()?;
            let changelogs = release.assets.iter().filter_map(|asset| {
                let language = asset.name.strip_prefix("changelog-")?.strip_suffix(".md")?;
                Some((language.to_owned(), asset.browser_download_url.clone()))
            });
            let changelogs = changelogs.collect();
            let file = file(version);
            let asset = release.assets.into_iter().find(|it| it.name == file)?;
            Some(Release {
                changelogs,
                ..Release::new(version, asset.browser_download_url, asset.size)
            })
        })
        .max_by_key(|release| release.version)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn release(tag: &str, files: &[&str]) -> Value {
        let assets = files.iter().map(|name| {
            json!({ "name": name, "size": 4, "browser_download_url": format!("{tag}/{name}") })
        });
        json!({
            "tag_name": tag,
            "draft": false,
            "prerelease": false,
            "assets": assets.collect::<Vec<_>>(),
        })
    }

    fn newest(told: Value, name: &str) -> serde_json::Result<Option<String>> {
        let file = |version| format!("{name}-{version}.apk");
        let newest = newest_of(serde_json::from_value(told)?, file);
        Ok(newest.map(|release| format!("{} at {}", release.version, release.address)))
    }

    #[test]
    fn versions_are_compared_by_their_numbers() -> TestResult {
        assert!("0.10.0".parse::<Version>()? > "0.9.12".parse()?);
        assert_eq!("1.2.3".parse::<Version>()?.to_string(), "1.2.3");
        assert!("1.2".parse::<Version>().is_err());
        assert!("1.2.3-beta".parse::<Version>().is_err());
        Ok(())
    }

    #[test]
    fn an_application_finds_its_own_files() -> TestResult {
        let mut draft = release("v0.3.0", &["cinema-0.3.0.apk"]);
        draft["draft"] = true.into();
        let told = json!([
            draft,
            // It has nothing for Cinema on this system.
            release("v0.2.0", &["cinema-0.2.0.AppImage", "reader-0.2.0.apk"]),
            release("v0.1.9", &["cinema-0.1.9.apk"]),
            release("v0.1.10", &["cinema.apk", "cinema-0.1.10.apk"]),
            // Its tag is no version of all the applications.
            release("reader-v0.4.0", &["reader-0.4.0.apk"]),
        ]);
        let cinema = newest(told.clone(), "cinema")?;
        assert_eq!(
            cinema.as_deref(),
            Some("0.1.10 at v0.1.10/cinema-0.1.10.apk")
        );
        let reader = newest(told.clone(), "reader")?;
        assert_eq!(reader.as_deref(), Some("0.2.0 at v0.2.0/reader-0.2.0.apk"));
        assert_eq!(newest(told, "music")?, None);
        Ok(())
    }

    #[test]
    fn a_release_brings_its_changelogs() -> TestResult {
        let files = ["cinema-0.2.0.apk", "changelog-en.md", "changelog-fr.md"];
        let told = serde_json::from_value(json!([release("v0.2.0", &files)]))?;
        let newest = newest_of(told, |version| format!("cinema-{version}.apk"));
        let newest = newest.ok_or("nothing was found")?;
        let expected = ["en", "fr"].map(|language| {
            let address = format!("v0.2.0/changelog-{language}.md");
            (language.to_owned(), address)
        });
        assert_eq!(newest.changelogs, expected);
        Ok(())
    }
}
