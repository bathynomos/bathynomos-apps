//! The servers that the listener linked, and who they are there.

use std::fmt;
use std::panic::resume_unwind;
use std::sync::Arc;
use std::thread;

use bathynomos_kit::address::first;
use bathynomos_kit::http;
use bathynomos_kit::jellyfin as kit;
use bathynomos_kit::servers;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::scoped::Scoped;
use super::{Result, Server, jellyfin, subsonic};

/// Never shown, not even in a journal.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(pub String);

impl fmt::Debug for Password {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Password")
    }
}

/// A server that answered, before anyone signs in.
#[derive(Debug, Clone)]
pub enum Found {
    Jellyfin(kit::Server),
    Subsonic(subsonic::Found),
}

impl Found {
    /// As its listeners know it.
    pub fn name(&self) -> &str {
        match self {
            Self::Jellyfin(_) => "Jellyfin",
            Self::Subsonic(found) => &found.name,
        }
    }
}

/// Looks for a server of any kind at an address as the listener types it.
pub fn find(typed: &str) -> http::Result<Found> {
    let device = Uuid::new_v4().to_string();
    // Each takes its time when nothing answers.
    let (jellyfin, subsonic) = thread::scope(|scope| {
        let jellyfin = scope.spawn(|| kit::Server::at(jellyfin::APPLICATION, typed, &device));
        let subsonic = subsonic::at(typed);
        let jellyfin = jellyfin.join();
        (
            jellyfin.unwrap_or_else(|panic| resume_unwind(panic)),
            subsonic,
        )
    });
    let found = [jellyfin.map(Found::Jellyfin), subsonic.map(Found::Subsonic)];
    first(found.into_iter())
}

/// A listener who is signed in, to be kept from one run to the next.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    /// As [`Found::name`].
    pub server: String,
    /// The one that the listener typed.
    pub name: String,
    pub address: String,
    access: Access,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Access {
    Jellyfin(kit::Account),
    Subsonic(subsonic::Account),
}

impl fmt::Debug for Account {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Never what lets them in: this may end up in a journal.
        write!(formatter, "Account({})", self.server)
    }
}

/// The file of who the listener is on their servers.
pub const KEPT: &str = "servers.json";

impl Account {
    /// What it names is in the scope of the [owner](servers::Account::owner).
    pub fn open(&self) -> Arc<dyn Server> {
        let scope = servers::Account::owner(self);
        match self.access.clone() {
            Access::Jellyfin(account) => {
                let server = account.server(jellyfin::APPLICATION);
                let server = jellyfin::Server::new(server, account.session);
                Arc::new(Scoped::new(server, scope))
            }
            Access::Subsonic(account) => {
                Arc::new(Scoped::new(subsonic::Server::new(account), scope))
            }
        }
    }

    /// Tells the server that this account is of no use any more.
    pub fn sign_out(&self) -> Result<()> {
        if let Access::Jellyfin(account) = &self.access {
            let server = account.server(jellyfin::APPLICATION);
            server.sign_out(&account.session)?;
        }
        Ok(())
    }
}

impl servers::Account for Account {
    fn owner(&self) -> String {
        let listener = match &self.access {
            // It does not change with the address of the server.
            Access::Jellyfin(account) => account.session.viewer.clone(),
            // No server tells two listeners apart by their capitals.
            Access::Subsonic(account) => {
                format!("{}/{}", account.address, account.name.to_lowercase())
            }
        };
        Uuid::new_v5(&Uuid::NAMESPACE_URL, listener.as_bytes()).to_string()
    }

    fn kind(&self) -> &str {
        &self.server
    }

    fn site(&self) -> &str {
        &self.address
    }

    fn person(&self) -> &str {
        &self.name
    }
}

pub fn sign_in(found: &Found, name: &str, password: &Password) -> Result<Account> {
    let (address, access) = match found {
        Found::Jellyfin(server) => {
            let session = server.sign_in(name, &password.0)?;
            let account = kit::Account::new(server, session);
            (server.address(), Access::Jellyfin(account))
        }
        Found::Subsonic(found) => {
            let account = subsonic::Account::new(&found.address, name, &password.0);
            subsonic::Server::new(account.clone()).greet()?;
            (&*found.address, Access::Subsonic(account))
        }
    };
    Ok(Account {
        address: address.to_owned(),
        server: found.name().to_owned(),
        name: name.to_owned(),
        access,
    })
}

#[cfg(test)]
mod tests {
    use bathynomos_kit::servers::Account as _;

    use super::*;

    fn account(address: &str, name: &str, password: &str) -> Account {
        Account {
            server: "Navidrome".to_owned(),
            name: name.to_owned(),
            address: address.to_owned(),
            access: Access::Subsonic(subsonic::Account::new(address, name, password)),
        }
    }

    #[test]
    fn a_listener_who_signs_in_again_is_the_same() {
        let ada = account("http://nas", "Ada", "secret");
        let owner = |address, name| account(address, name, "another").owner();
        assert_eq!(owner("http://nas", "ada"), ada.owner());
        assert_ne!(owner("http://nas", "Bo"), ada.owner());
        assert_ne!(owner("http://other", "Ada"), ada.owner());
    }
}
