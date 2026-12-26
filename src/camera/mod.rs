//! Accès à l'appareil : transport PTP, commandes Fuji et fil de travail.

pub mod card;
pub mod backups;
pub mod fuji;
#[cfg(target_os = "macos")]
pub mod icc;
pub mod worker;

pub const PTP_OK: u16 = 0x2001;

pub struct Reply {
    pub data: Vec<u8>,
    pub code: u16,
}

/// Un canal qui sait envoyer une commande PTP et rendre la réponse.
pub trait Transport {
    fn command(&self, op: u16, params: &[u32], out: Option<&[u8]>) -> Result<Reply, String>;

    /// Comme `command`, mais toute réponse autre que « OK » est une erreur.
    fn call(&self, op: u16, params: &[u32], out: Option<&[u8]>) -> Result<Vec<u8>, String> {
        let r = self.command(op, params, out)?;
        if r.code == PTP_OK {
            Ok(r.data)
        } else {
            Err(tf!("the camera refused command 0x{op:04X} (response 0x{:04X})", "l'appareil a refusé la commande 0x{op:04X} (réponse 0x{:04X})", r.code))
        }
    }
}
