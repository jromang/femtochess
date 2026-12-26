//! What fails is said, each failure as its own, and costs no more than itself.

use std::io;

use femtochess_core::preferences::{Opponent, Preferences};
use femtochess_platform::Secrets;
use femtochess_test_support::warnings;

use crate::support::{Card, Device, Failing, Plain, Setup};

/// Secrets with one value in them, that nothing can be added to: a board's NVS that is full.
struct Full {
    key: String,
    value: &'static str,
}

impl Secrets for Full {
    fn get(&self, key: &str) -> Option<String> {
        (key == self.key).then(|| self.value.to_string())
    }

    fn set(&mut self, _key: &str, _value: &str) -> io::Result<()> {
        Err(io::ErrorKind::StorageFull.into())
    }

    fn remove(&mut self, _key: &str) -> io::Result<()> {
        Ok(())
    }
}

/// A corrupt endgame table, a profile that cannot be read and an engine out of reach: the device
/// plays on, and each is logged once.
#[test]
fn a_table_a_profile_and_an_engine_each_say_what_failed() {
    let card = Card::new("failures");
    card.add_engines();
    let tables = femtochess_tablebase::DIR;
    card.write(&format!("{tables}/KRvK.rtbw"), [0; 79]);
    card.write("config/profiles.json", r#"[{"name": "Club"}]"#);
    let setup = Setup::on(&card).engines(|cast| cast.makers(|| Failing::maia(2), Plain::gaia));
    let (device, logged) = warnings(|| {
        let mut device = setup.play();
        device.play("e2e4");
        device.until(|device| device.session().engine_lost());
        device.until(Device::engine_moved);
        device
    });
    assert!(device.ui().profiles().is_empty());
    for what in ["KRvK.rtbw", "config/profiles.json", "cut"] {
        let told = logged.iter().filter(|line| line.contains(what)).count();
        assert_eq!(told, 1, "{what}: {logged:#?}");
    }
}

/// The board's id for the computers of the network cannot be kept: the application starts, without
/// them.
#[test]
fn a_board_that_keeps_no_id_starts_without_the_computers() {
    let card = Card::new("no-id");
    card.write("engines/maia3/maia3-5m.safetensors", "a stand-in");
    card.prefer(&Preferences {
        computer: Some(("b1d9e".into(), "Study PC".into())),
        opponent: Opponent::Strong,
        ..Preferences::default()
    });
    let mut setup = Setup::without_board(&card);
    setup.capabilities.wifi = true;
    let (device, logged) = warnings(|| {
        setup.start_with(|parts| {
            parts.secrets = Box::new(|| {
                Box::new(Full {
                    key: femtochess_remote::service::token_key("b1d9e"),
                    value: "token",
                })
            });
        })
    });
    assert_eq!(device.opponent(), "Maia 1500");
    assert_eq!(device.ui().preferences().opponent, Opponent::Strong);
    let full = io::Error::from(io::ErrorKind::StorageFull).to_string();
    let told = logged.iter().filter(|line| line.contains(&full)).count();
    assert_eq!(told, 1, "{logged:#?}");
}
