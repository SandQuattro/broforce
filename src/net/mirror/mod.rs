//! What the client shows is a mirror of the host: every picture, text, and shape on
//! his screen, whatever it is, and every sound that he plays.
//!
//! [`capture`] looks at the world of the host after every tick, [`store`] carries the
//! changes over, and [`show`] gives them back a little later on the client.

use bevy::prelude::*;

use super::NetSession;
use crate::menu::GameScreen;

pub mod capture;
pub mod parts;
mod playhead;
pub mod shapes;
pub mod show;
mod sounds;
pub mod store;

/// On the root of what only the player at this machine sees: his menus and his chat.
#[derive(Component, Default)]
pub struct Private;

/// Whether this machine shows the picture of the host, and not one of its own.
pub fn watches_host(net: Res<NetSession>, screen: Res<GameScreen>) -> bool {
    net.is_client() && is_mirrored(*screen)
}

/// The scenes that a client sees with the eyes of the host.
pub fn is_mirrored(screen: GameScreen) -> bool {
    matches!(
        screen,
        GameScreen::Playing
            | GameScreen::Paused
            | GameScreen::HeroSelect
            | GameScreen::Flight
            | GameScreen::Credits
    )
}
