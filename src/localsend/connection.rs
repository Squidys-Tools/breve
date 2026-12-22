//! One request to a device over TLS, on a connection of its own. Devices have certificates they
//! signed themselves, so what says who one is isn't its name but its certificate's fingerprint:
//! learnt when it is found, and held to when files are sent.

use std::io::{self, BufReader, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, ring, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{
    CertificateError, ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme,
    StreamOwned,
};

use super::identity::{Identity, fingerprint};
use crate::log::LogErr;
use model::localsend::{PORT, Reply, reply, request};

/// Stops a job from another thread: its socket is shut, so a read that waits on the other person
/// ends at once.
#[derive(Default)]
pub struct Stop {
    stopped: AtomicBool,
    socket: Mutex<Option<TcpStream>>,
}

impl Stop {
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Some(socket) = self.socket().take() {
            // The other end may have closed it already.
            #[expect(clippy::let_underscore_must_use, reason = "nothing is left to shut")]
            let _ = socket.shutdown(Shutdown::Both);
        }
    }

    pub fn stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    fn socket(&self) -> std::sync::MutexGuard<'_, Option<TcpStream>> {
        self.socket.lock().unwrap_or_else(|err| err.into_inner())
    }

    fn watch(&self, socket: &TcpStream) -> io::Result<()> {
        *self.socket() = Some(socket.try_clone()?);
        if self.stopped() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        Ok(())
    }
}

#[expect(
    deprecated,
    reason = "its successor builds a large C library, for a post-quantum exchange no LocalSend offers"
)]
pub fn provider() -> Arc<CryptoProvider> {
    Arc::new(ring::default_provider())
}

pub struct Client {
    config: Arc<ClientConfig>,
}

impl Client {
    /// Speaks as `identity`, to the device whose certificate has the fingerprint `only`, or to
    /// any while looking for them.
    pub fn new(identity: &Identity, only: Option<String>) -> Result<Client, rustls::Error> {
        let provider = provider();
        let known = Arc::new(Known {
            provider: provider.clone(),
            only,
        });
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .dangerous()
            .with_custom_certificate_verifier(known)
            .with_client_auth_cert(vec![identity.certificate.clone()], identity.key.clone_key())?;
        Ok(Client {
            config: Arc::new(config),
        })
    }

    pub fn connect(
        &self,
        host: Ipv4Addr,
        wait: Wait,
        stop: Option<&Stop>,
    ) -> io::Result<Connection> {
        let socket = TcpStream::connect_timeout(&SocketAddr::from((host, PORT)), wait.connect)?;
        if let Some(stop) = stop {
            stop.watch(&socket)?;
        }
        socket.set_nodelay(true)?;
        socket.set_write_timeout(Some(STALLED))?;
        socket.set_read_timeout(Some(wait.connect.max(HANDSHAKE)))?;
        let tls = ClientConnection::new(self.config.clone(), ServerName::from(host))
            .map_err(io::Error::other)?;
        let mut stream = StreamOwned::new(tls, socket);
        while stream.conn.is_handshaking() {
            stream.conn.complete_io(&mut stream.sock)?;
        }
        stream.sock.set_read_timeout(wait.answer)?;
        Ok(Connection { host, stream })
    }
}

/// A device that takes nothing for this long is gone.
const STALLED: Duration = Duration::from_secs(30);
const HANDSHAKE: Duration = Duration::from_secs(3);

/// How long a request waits, for the connection and then for its answer.
#[derive(Clone, Copy)]
pub struct Wait {
    pub connect: Duration,
    /// `None` waits for a person.
    pub answer: Option<Duration>,
}

pub struct Connection {
    host: Ipv4Addr,
    stream: StreamOwned<ClientConnection, TcpStream>,
}

impl Connection {
    /// The fingerprint of the device's certificate.
    pub fn fingerprint(&self) -> Option<String> {
        let certificates = self.stream.conn.peer_certificates()?;
        certificates.first().map(fingerprint)
    }

    /// Send a request, its body written by `body`, and read the answer.
    pub fn send(
        mut self,
        method: &str,
        path: &str,
        kind: &str,
        length: u64,
        body: impl FnOnce(&mut dyn Write) -> io::Result<()>,
    ) -> io::Result<Reply> {
        let head = request(method, self.host, path, kind, length);
        self.stream.write_all(head.as_bytes())?;
        body(&mut self.stream)?;
        self.stream.flush()?;
        reply(&mut BufReader::new(self.stream))
    }
}

/// Takes a device's own certificate for what it is, if it is the one expected.
#[derive(Debug)]
struct Known {
    provider: Arc<CryptoProvider>,
    only: Option<String>,
}

impl ServerCertVerifier for Known {
    fn verify_server_cert(
        &self,
        certificate: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        match &self.only {
            Some(only) if *only != fingerprint(certificate) => {
                Err(CertificateError::ApplicationVerificationFailure.into())
            }
            Some(_) | None => Ok(ServerCertVerified::assertion()),
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let algorithms = &self.provider.signature_verification_algorithms;
        verify_tls12_signature(message, certificate, signed, algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let algorithms = &self.provider.signature_verification_algorithms;
        verify_tls13_signature(message, certificate, signed, algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        (self.provider.signature_verification_algorithms).supported_schemes()
    }
}

/// Tell the device it is over, without waiting long: it may be gone.
pub fn tell(client: &Client, host: Ipv4Addr, path: &str) {
    const SHORT: Duration = Duration::from_secs(2);
    let wait = Wait {
        connect: SHORT,
        answer: Some(SHORT),
    };
    (client.connect(host, wait, None))
        .and_then(|connection| connection.send("POST", path, "application/json", 0, |_| Ok(())))
        .log_err();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_is_held_to_its_certificate() {
        let (one, other) = (Identity::make().unwrap(), Identity::make().unwrap());
        let takes = |only: Option<String>, shown: &Identity| {
            let known = Known {
                provider: provider(),
                only,
            };
            let name = ServerName::from(Ipv4Addr::LOCALHOST);
            let now = UnixTime::since_unix_epoch(Duration::ZERO);
            known
                .verify_server_cert(&shown.certificate, &[], &name, &[], now)
                .is_ok()
        };
        assert!(takes(None, &one));
        assert!(takes(Some(one.fingerprint()), &one));
        assert!(!takes(Some(one.fingerprint()), &other));
    }
}
