//! What breve shows other devices: this computer's name, and a certificate of its own.
//! A device knows a sender again by its certificate, so breve keeps one for good.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use sha2::{Digest, Sha256};

use crate::log::LogErr;
use crate::transform::fetch::root;
use model::download::hex;

pub struct Identity {
    pub certificate: CertificateDer<'static>,
    pub key: PrivateKeyDer<'static>,
}

impl Identity {
    /// The one kept, or a new one, kept from now on.
    pub fn load() -> io::Result<Identity> {
        let file = root()?.join("localsend.pem");
        if let Ok(kept) = fs::read(&file)
            && let Some(identity) = Identity::read(&kept).log_err()
        {
            return Ok(identity);
        }
        let made = make().map_err(io::Error::other)?;
        // Without it kept, a device asks again as if for a new sender; the files still go.
        keep(&file, &made).log_err();
        Identity::read(made.as_bytes())
    }

    #[cfg(test)]
    pub fn make() -> io::Result<Identity> {
        Identity::read(make().map_err(io::Error::other)?.as_bytes())
    }

    fn read(pem: &[u8]) -> io::Result<Identity> {
        Ok(Identity {
            certificate: CertificateDer::from_pem_slice(pem).map_err(io::Error::other)?,
            key: PrivateKeyDer::from_pem_slice(pem).map_err(io::Error::other)?,
        })
    }

    pub fn fingerprint(&self) -> String {
        fingerprint(&self.certificate)
    }
}

/// A certificate's name in LocalSend: its SHA-256, in capitals.
pub fn fingerprint(certificate: &CertificateDer) -> String {
    hex(&Sha256::digest(certificate)).to_ascii_uppercase()
}

fn make() -> Result<String, rcgen::Error> {
    let key = rcgen::KeyPair::generate()?;
    let mut params = rcgen::CertificateParams::default();
    params.distinguished_name = rcgen::DistinguishedName::new();
    (params.distinguished_name).push(rcgen::DnType::CommonName, "Breve");
    let certificate = params.self_signed(&key)?;
    Ok(format!("{}{}", key.serialize_pem(), certificate.pem()))
}

/// For this user's eyes only; on Windows the folder already is.
fn keep(file: &Path, pem: &str) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(file)?.write_all(pem.as_bytes())
}

/// What kind of computer this is, as the other device shows it.
pub const SYSTEM: &str = if cfg!(windows) { "Windows" } else { "Linux" };

/// This computer's name, as the other device shows it.
pub fn computer_name() -> String {
    let name = if cfg!(windows) {
        std::env::var("COMPUTERNAME").ok()
    } else {
        fs::read_to_string("/proc/sys/kernel/hostname").ok()
    };
    (name.map(|name| name.trim().to_owned()))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Breve".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_made_identity_reads_back_as_itself() {
        let made = make().unwrap();
        let (one, two) = (
            Identity::read(made.as_bytes()).unwrap(),
            Identity::read(made.as_bytes()).unwrap(),
        );
        assert_eq!(one.fingerprint(), two.fingerprint());
        assert_eq!(one.fingerprint().len(), 64);
        assert!(Identity::read(b"").is_err());
    }
}
