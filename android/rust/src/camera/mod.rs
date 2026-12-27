//! Les commandes de l'appareil : le même code que l'application Mac.

#[path = "../../../../src/camera/transport.rs"]
mod transport;
pub use transport::*;

#[path = "../../../../src/camera/backups.rs"]
pub mod backups;
#[path = "../../../../src/camera/card.rs"]
pub mod card;
#[path = "../../../../src/camera/fuji.rs"]
pub mod fuji;
