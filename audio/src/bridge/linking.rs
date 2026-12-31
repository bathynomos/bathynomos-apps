//! How the view is told of the servers that the listener links.

use bathynomos_audio_core::server::Trouble;
use bathynomos_kit::servers::{Account as _, names};
use bathynomos_kit_ui::described::{Describe, Described};
use cxx_qt::CxxQtType;

use super::audio::ffi::Audio;
use crate::linking::Question;

fn trouble(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::Unreachable => "unreachable",
        Trouble::Untrusted => "untrusted",
        Trouble::Starting => "starting",
        Trouble::NoServer => "no-server",
        Trouble::Refused => "refused",
        Trouble::Forbidden => "forbidden",
        Trouble::NoTokens => "no-tokens",
        Trouble::Failed => "failed",
    }
}

impl Audio {
    /// The `servers` that are linked. Each has a `name`, its `address`, who is signed in
    /// there (`person`), why it does not give its music (`trouble`), and whether what
    /// plays comes from it (`plays`).
    pub fn linked(&self) -> Described {
        let stage = &self.rust().stage;
        let servers: Vec<_> = stage.servers().iter().collect();
        let described = servers.iter().zip(names(&servers)).map(|(linked, name)| {
            let account = &linked.account;
            let owner = account.owner();
            Described::default()
                .text("name", &name)
                .text("address", account.site())
                .text("person", account.person())
                .text_if("trouble", stage.trouble(&owner).map(trouble))
                .with("plays", &stage.plays_from(&owner))
        });
        Described::default().list("servers", described)
    }

    /// The `question`: `address`, `name`, `password` or `podcast`; whether the server is to
    /// answer (`waiting`), why what was typed did not do (`trouble`), and the kind
    /// of the server once it is found (`server`).
    pub fn asking(&self) -> Described {
        let Some(linking) = self.rust().stage.linking() else {
            return Described::default();
        };
        let question = match linking.question() {
            Question::Address => "address",
            Question::Name => "name",
            Question::Password => "password",
            Question::Podcast => "podcast",
        };
        Described::default()
            .text("question", question)
            .with("waiting", &linking.is_waiting())
            .text_if("trouble", linking.trouble().map(trouble))
            .text_if("server", linking.server())
    }
}
