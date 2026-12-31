//! A server that has something else than books. The application that links it speaks to
//! it; here, it is found, signed in to and reached as the others are.

use std::sync::Arc;

use serde_json::Value;
use ureq::Agent;

use super::Result;
use crate::archive::Source;
use crate::shelf::{self, Book, Category, Cover, Details, Error, Pages, Part, Progress, Series};

/// Speaks to it. Its calls block.
pub trait Guest: Send + Sync {
    /// Where the server itself is, if it is one of these that answers at this address.
    fn answers(&self, address: &str, agent: &Agent) -> Result<Option<String>>;

    /// Gives what stands for the password from then on, to be kept with the account: a
    /// map, which no other kind of server gives.
    fn sign_in(&self, address: &str, name: &str, password: &str, agent: &Agent) -> Result<Value>;

    /// Fails when the server does not answer, or does not know this key any more.
    fn greet(&self, key: &Value, agent: &Agent) -> Result<()>;
}

/// The shelf of a server that has no book.
pub(super) struct Bare {
    pub guest: Arc<dyn Guest>,
    pub key: Value,
    pub agent: Agent,
}

impl shelf::Shelf for Bare {
    fn libraries(&self) -> shelf::Result<Vec<Category>> {
        self.guest.greet(&self.key, &self.agent)?;
        Ok(Vec::new())
    }

    fn started(&self) -> shelf::Result<Vec<Book>> {
        Ok(Vec::new())
    }

    fn latest(&self, _: Option<&Category>) -> shelf::Result<Part> {
        Ok(Part::default())
    }

    fn all(&self, _: Option<&Category>, _: usize) -> shelf::Result<Part> {
        Ok(Part::default())
    }

    fn search(&self, _: &str) -> shelf::Result<Vec<Series>> {
        Ok(Vec::new())
    }

    fn details(&self, _: &str) -> shelf::Result<Details> {
        Err(Error::Gone)
    }

    fn pages(&self, _: &str) -> shelf::Result<Pages> {
        Err(Error::Gone)
    }

    fn novel(&self, _: &str) -> shelf::Result<Box<dyn Source>> {
        Err(Error::Gone)
    }

    fn page(&self, _: &str, _: usize, _: &dyn Fn() -> bool) -> shelf::Result<Vec<u8>> {
        Err(Error::Gone)
    }

    fn cover(&self, _: &Cover) -> shelf::Result<Vec<u8>> {
        Err(Error::Gone)
    }

    fn mark(&self, _: &str, _: Progress) -> shelf::Result<()> {
        Err(Error::Gone)
    }
}
