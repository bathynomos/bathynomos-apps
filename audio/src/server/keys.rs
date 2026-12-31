//! The keys of the listener on the servers that change them all the time. Whoever opens
//! a server shares its key: the server takes no other one than the last.

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bathynomos_kit::files;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use tracing::warn;

use super::Result;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tokens {
    /// Lets the listener in, for a while.
    pub access: String,
    /// Gives other tokens, once.
    pub refresh: String,
}

/// What a listener who signs in is given.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    pub since: Timestamp,
    pub tokens: Tokens,
}

/// Has a file for each account, in a directory.
#[derive(Clone, Default)]
pub struct Keyring {
    directory: PathBuf,
    keys: Arc<Mutex<HashMap<String, Arc<Key>>>>,
}

pub struct Key {
    since: Timestamp,
    /// Held while the server gives others.
    tokens: Mutex<Tokens>,
    /// `None` once the listener has left, or signed in again. Never held for long.
    file: Mutex<Option<PathBuf>>,
}

impl Keyring {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            keys: Arc::default(),
        }
    }

    /// That of an account that was given this. The tokens that came after are in its file.
    pub fn key(&self, owner: &str, grant: &Grant) -> Arc<Key> {
        let mut keys = lock(&self.keys);
        let known = keys.get(owner);
        if let Some(known) = known.filter(|it| it.since == grant.since) {
            return Arc::clone(known);
        }
        if known.is_some_and(|it| it.since > grant.since) {
            // The listener has signed in again since.
            return Arc::new(Key::new(grant.clone(), None));
        }
        let file = self.file_of(owner);
        let kept = files::read_undamaged::<Grant>(&file).unwrap_or_else(|error| {
            warn!(%error, "the key of a server is not read");
            None
        });
        let kept = kept.filter(|it| it.since == grant.since);
        let grant = kept.unwrap_or_else(|| grant.clone());
        let key = Arc::new(Key::new(grant, Some(file)));
        if let Some(before) = keys.insert(owner.to_owned(), Arc::clone(&key)) {
            *lock(&before.file) = None;
        }
        key
    }

    /// Forgets the key of a listener who leaves, unless they have signed in again since.
    pub fn remove(&self, owner: &str, grant: &Grant) -> io::Result<()> {
        let key = self.key(owner, grant);
        let mut file = lock(&key.file);
        match file.take() {
            Some(file) => files::discard(&file),
            None => Ok(()),
        }
    }

    fn file_of(&self, owner: &str) -> PathBuf {
        self.directory.join(owner).with_extension("json")
    }
}

impl Key {
    fn new(grant: Grant, file: Option<PathBuf>) -> Self {
        Self {
            since: grant.since,
            tokens: Mutex::new(grant.tokens),
            file: Mutex::new(file),
        }
    }

    pub fn tokens(&self) -> Tokens {
        lock(&self.tokens).clone()
    }

    /// The token that lets the listener in, now that the server refuses `refused`. `ask`
    /// gives the next ones for the one that it takes. The others wait for them.
    pub fn renew(&self, refused: &str, ask: impl FnOnce(&str) -> Result<Tokens>) -> Result<String> {
        let mut tokens = lock(&self.tokens);
        if tokens.access == refused {
            *tokens = ask(&tokens.refresh)?;
            let grant = Grant {
                since: self.since,
                tokens: tokens.clone(),
            };
            if let Some(file) = &*lock(&self.file)
                && let Err(error) = files::keep(file, &grant)
            {
                warn!(%error, "the listener may have to sign in again");
            }
        }
        Ok(tokens.access.clone())
    }
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(name: &str) -> Tokens {
        Tokens {
            access: name.to_owned(),
            refresh: format!("{name} next"),
        }
    }

    fn grant(second: i64, name: &str) -> Grant {
        Grant {
            since: Timestamp::constant(second, 0),
            tokens: tokens(name),
        }
    }

    #[test]
    fn a_key_is_renewed_once_for_all_and_lasts() -> anyhow::Result<()> {
        let directory = tempfile::tempdir()?;
        let ring = || Keyring::new(directory.path().to_owned());
        let first = grant(1, "one");
        let shared = ring();
        let (here, there) = (shared.key("ada", &first), shared.key("ada", &first));
        let renewed = here.renew("one", |refresh| {
            assert_eq!(refresh, "one next");
            Ok(tokens("two"))
        });
        assert_eq!(renewed?, "two");
        let known = there.renew("one", |_| panic!("the server was asked twice"));
        assert_eq!(known?, "two");
        assert_eq!(ring().key("ada", &first).tokens().access, "two");
        Ok(())
    }

    #[test]
    fn who_signs_in_again_has_the_key_that_they_are_given() -> anyhow::Result<()> {
        let directory = tempfile::tempdir()?;
        let ring = Keyring::new(directory.path().to_owned());
        let (first, second) = (grant(1, "one"), grant(2, "two"));
        let before = ring.key("ada", &first);
        assert_eq!(ring.key("ada", &second).tokens().access, "two");
        // What was opened before does not write over it, nor what still comes.
        before.renew("one", |_| Ok(tokens("old")))?;
        assert_eq!(ring.key("ada", &first).tokens().access, "one");
        ring.remove("ada", &first)?;
        assert_eq!(ring.key("ada", &second).tokens().access, "two");
        Ok(())
    }

    #[test]
    fn nothing_is_left_of_who_leaves() -> anyhow::Result<()> {
        let directory = tempfile::tempdir()?;
        let ring = Keyring::new(directory.path().to_owned());
        let first = grant(1, "one");
        let key = ring.key("ada", &first);
        key.renew("one", |_| Ok(tokens("two")))?;
        ring.remove("ada", &first)?;
        key.renew("two", |_| Ok(tokens("three")))?;
        assert_eq!(std::fs::read_dir(directory.path())?.count(), 0);
        Ok(())
    }
}
