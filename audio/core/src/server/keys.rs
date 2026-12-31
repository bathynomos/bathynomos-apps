//! The keys of the listener on the servers that change them all the time, and what asks
//! each server. Whoever opens a server shares its key: the server takes no other one than
//! the last.

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bathynomos_kit::{files, http};
use serde::{Deserialize, Serialize};
use tracing::warn;
use ureq::Agent;
use uuid::Uuid;

use super::Result;

/// The directory of the keys that are kept.
pub const KEYS: &str = "keys";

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
    /// Another one each time that they sign in.
    pub id: Uuid,
    pub tokens: Tokens,
}

/// Has a file for each account, in a directory.
#[derive(Clone)]
pub struct Keyring {
    directory: PathBuf,
    ring: Arc<Mutex<Ring>>,
    agent_of: AgentOf,
}

/// Gives what asks the server that has this address.
pub type AgentOf = Arc<dyn Fn(&str) -> Agent + Send + Sync>;

impl Default for Keyring {
    fn default() -> Self {
        Self::new(PathBuf::new())
    }
}

#[derive(Default)]
struct Ring {
    /// By what the listener was given.
    keys: HashMap<Uuid, Arc<Key>>,
    /// The last of each account, which has its file.
    last: HashMap<String, Uuid>,
}

pub struct Key {
    grant: Uuid,
    /// Held while the server gives others.
    tokens: Mutex<Tokens>,
    /// `None` once the listener has left, or signed in again. Never held for long.
    file: Mutex<Option<PathBuf>>,
}

impl Keyring {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            ring: Arc::default(),
            agent_of: Arc::new(|_| http::agent()),
        }
    }

    /// The servers are asked with these agents, which may know another way to them.
    pub fn through(self, agent_of: AgentOf) -> Self {
        Self { agent_of, ..self }
    }

    pub fn agent(&self, address: &str) -> Agent {
        (self.agent_of)(address)
    }

    /// That of an account that was given this. The tokens that came after are in its file.
    pub fn key(&self, owner: &str, grant: &Grant) -> Arc<Key> {
        let mut ring = lock(&self.ring);
        if let Some(known) = ring.keys.get(&grant.id) {
            return Arc::clone(known);
        }
        if ring.last.contains_key(owner) {
            // The listener has signed in again since.
            return ring.put(Key::new(grant.clone(), None));
        }
        let file = self.file_of(owner);
        let kept = files::read_undamaged::<Grant>(&file).unwrap_or_else(|error| {
            warn!(%error, "the key of a server is not read");
            None
        });
        let kept = kept.filter(|it| it.id == grant.id);
        ring.last.insert(owner.to_owned(), grant.id);
        ring.put(Key::new(kept.unwrap_or_else(|| grant.clone()), Some(file)))
    }

    /// The listener has signed in again: this replaces what they were given before.
    pub fn adopt(&self, owner: &str, grant: &Grant) {
        let mut ring = lock(&self.ring);
        let before = ring.last.insert(owner.to_owned(), grant.id);
        if let Some(before) = before.and_then(|it| ring.keys.get(&it)) {
            *lock(&before.file) = None;
        }
        ring.put(Key::new(grant.clone(), Some(self.file_of(owner))));
    }

    /// Forgets the key of a listener who leaves.
    pub fn remove(&self, owner: &str, grant: &Grant) -> io::Result<()> {
        let key = self.key(owner, grant);
        let mut ring = lock(&self.ring);
        ring.keys.remove(&grant.id);
        if ring.last.get(owner) == Some(&grant.id) {
            ring.last.remove(owner);
        }
        match lock(&key.file).take() {
            Some(file) => files::discard(&file),
            None => Ok(()),
        }
    }

    fn file_of(&self, owner: &str) -> PathBuf {
        self.directory.join(owner).with_extension("json")
    }
}

impl Ring {
    fn put(&mut self, key: Key) -> Arc<Key> {
        let key = Arc::new(key);
        self.keys.insert(key.grant, Arc::clone(&key));
        key
    }
}

impl Key {
    fn new(grant: Grant, file: Option<PathBuf>) -> Self {
        Self {
            grant: grant.id,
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
                id: self.grant,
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

    fn grant(name: &str) -> Grant {
        Grant {
            id: Uuid::new_v4(),
            tokens: tokens(name),
        }
    }

    #[test]
    fn a_key_is_renewed_once_for_all_and_lasts() -> anyhow::Result<()> {
        let directory = tempfile::tempdir()?;
        let ring = || Keyring::new(directory.path().to_owned());
        let first = grant("one");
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
        let (first, second) = (grant("one"), grant("two"));
        let before = ring.key("ada", &first);
        ring.adopt("ada", &second);
        assert_eq!(ring.key("ada", &second).tokens().access, "two");
        // What was opened before does not write over it, nor what still comes.
        before.renew("one", |_| Ok(tokens("old")))?;
        assert_eq!(ring.key("ada", &first).tokens().access, "old");
        assert_eq!(std::fs::read_dir(directory.path())?.count(), 0);
        ring.remove("ada", &first)?;
        assert_eq!(ring.key("ada", &second).tokens().access, "two");
        Ok(())
    }

    #[test]
    fn nothing_is_left_of_who_leaves() -> anyhow::Result<()> {
        let directory = tempfile::tempdir()?;
        let ring = Keyring::new(directory.path().to_owned());
        let first = grant("one");
        let key = ring.key("ada", &first);
        key.renew("one", |_| Ok(tokens("two")))?;
        ring.remove("ada", &first)?;
        key.renew("two", |_| Ok(tokens("three")))?;
        assert_eq!(std::fs::read_dir(directory.path())?.count(), 0);
        Ok(())
    }
}
