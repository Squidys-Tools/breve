//! The requests, each on a connection and a thread of its own.

use std::io::{self, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use rustls::client::danger::HandshakeSignatureValid;
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{
    DigitallySignedStruct, DistinguishedName, ServerConfig, ServerConnection, SignatureScheme,
    StreamOwned,
};

use super::super::connection::provider;
use super::super::identity::{Identity, SYSTEM, computer_name, fingerprint};
use super::beacon::Beacon;
use super::desk::{Answer, Desk, Event, Over, open};
use super::landing::Landing;
use crate::log;
use crate::log::LogErr;
use model::download::hex;
use model::localsend::receive::{Coming, MAX_REQUEST, Offer, PREPARE, REGISTER, Session, UPLOAD};
use model::localsend::{Head, INFO, Me, WITHDRAW, response};

/// Connections served at once: a sender has a few, and anyone can connect.
const SERVED: usize = 32;
/// How long a request may take to arrive, but for a file.
const PROMPT: Duration = Duration::from_secs(10);
/// A file that brings nothing for this long is lost.
const STALLED: Duration = Duration::from_secs(30);
const PAUSE: Duration = Duration::from_secs(1);
const PIECE: usize = 256 * 1024;

type Stream = StreamOwned<ServerConnection, TcpStream>;

struct Listener {
    config: Arc<ServerConfig>,
    provider: Arc<CryptoProvider>,
    /// What we say of ourselves.
    said: Vec<u8>,
    desk: Arc<Desk>,
}

/// Serve what comes in on `socket` until `over`, and one more connection wakes it.
pub fn run(
    socket: &TcpListener,
    desk: Arc<Desk>,
    beacon: Option<Arc<Beacon>>,
    over: &Arc<AtomicBool>,
) -> io::Result<()> {
    let identity = Arc::new(Identity::load()?);
    let (name, fingerprint) = (computer_name(), identity.fingerprint());
    let me = || Me::new(&name, SYSTEM, &fingerprint);
    let provider = provider();
    let listener = Arc::new(Listener {
        config: Arc::new(config(&identity, provider.clone()).map_err(io::Error::other)?),
        provider,
        said: me().said()?,
        desk,
    });
    let calls = beacon.and_then(|beacon| {
        beacon.call_with(me().announced().log_err()?);
        let (said, over) = (listener.said.clone(), over.clone());
        (thread::Builder::new().name("breve-localsend-beacon".into()))
            .spawn(move || beacon.listen(&identity, &said, &over))
            .log_err()
    });
    let served = Arc::new(AtomicUsize::new(0));
    loop {
        let accepted = socket.accept();
        if over.load(Ordering::SeqCst) {
            break;
        }
        let (connection, from) = match accepted {
            Ok((connection, SocketAddr::V4(from))) => (connection, *from.ip()),
            Ok((_, SocketAddr::V6(_))) => continue,
            Err(err) => {
                log(&format!("localsend listener: {err}"));
                thread::sleep(PAUSE);
                continue;
            }
        };
        if served.load(Ordering::Relaxed) >= SERVED {
            continue;
        }
        served.fetch_add(1, Ordering::Relaxed);
        let (listener, done) = (listener.clone(), served.clone());
        let spawned = (thread::Builder::new().name("breve-localsend-serve".into()))
            .spawn(move || {
                if let Err(err) = listener.serve(connection, from) {
                    log(&format!("localsend from {from}: {err}"));
                }
                done.fetch_sub(1, Ordering::Relaxed);
            })
            .log_err();
        if spawned.is_none() {
            served.fetch_sub(1, Ordering::Relaxed);
        }
    }
    if calls.is_some_and(|calls| calls.join().is_err()) {
        log("localsend beacon panicked");
    }
    Ok(())
}

fn config(
    identity: &Identity,
    provider: Arc<CryptoProvider>,
) -> Result<ServerConfig, rustls::Error> {
    ServerConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()?
        .with_client_cert_verifier(Arc::new(Shown { provider }))
        .with_single_cert(vec![identity.certificate.clone()], identity.key.clone_key())
}

impl Listener {
    fn serve(&self, socket: TcpStream, from: Ipv4Addr) -> io::Result<()> {
        socket.set_nodelay(true)?;
        socket.set_read_timeout(Some(PROMPT))?;
        socket.set_write_timeout(Some(PROMPT))?;
        let tls = ServerConnection::new(self.config.clone()).map_err(io::Error::other)?;
        let mut stream = StreamOwned::new(tls, socket);
        while stream.conn.is_handshaking() {
            stream.conn.complete_io(&mut stream.sock)?;
        }
        let mut stream = BufReader::new(stream);
        let head = Head::read(&mut stream)?;
        match (head.method.as_str(), head.path.as_str()) {
            ("GET", INFO) => finish(stream.into_inner(), 200, &self.said),
            ("POST", REGISTER) => {
                read_whole(&head, &mut stream)?;
                finish(stream.into_inner(), 200, &self.said)
            }
            ("POST", PREPARE) => self.prepare(&head, stream, from),
            ("POST", UPLOAD) => self.upload(&head, stream, from),
            ("POST", WITHDRAW) => {
                let known = self.desk.cancelled(from, head.asked("sessionId"));
                finish(stream.into_inner(), if known { 200 } else { 403 }, b"")
            }
            _ => finish(stream.into_inner(), 404, b""),
        }
    }

    fn prepare(
        &self,
        head: &Head,
        mut stream: BufReader<Stream>,
        from: Ipv4Addr,
    ) -> io::Result<()> {
        let body = read_whole(head, &mut stream)?;
        let stream = stream.into_inner();
        let Some(offer) = Offer::read(&body).filter(|offer| !offer.files.is_empty()) else {
            return finish(stream, 400, b"");
        };
        // Older senders show no certificate; one that does is who it shows.
        let shown = stream.conn.peer_certificates().and_then(<[_]>::first);
        if shown.is_some_and(|shown| !fingerprint(shown).eq_ignore_ascii_case(&offer.fingerprint)) {
            return finish(stream, 403, b"");
        }
        if !self.desk.claim(from) {
            return finish(stream, 409, b"");
        }
        log(&format!("localsend {from} offers {}", offer.what()));
        self.ask(stream, offer, from)
    }

    /// Ask the person, and if they take the files, stay until they are in. The desk is ours.
    fn ask(&self, mut stream: Stream, offer: Offer, from: Ipv4Addr) -> io::Result<()> {
        self.desk.tell(Event::Asked {
            from: offer.from.clone(),
            what: offer.what(),
            size: offer.size(),
            desk: self.desk.clone(),
        });
        let answer = self.desk.await_answer(|| hung_up(&mut stream));
        log(&format!("localsend offer answered {answer:?}"));
        match answer {
            Answer::Yes => {}
            Answer::No => {
                self.desk.free();
                return finish(stream, 403, b"");
            }
            Answer::Withdrawn => {
                self.desk.free();
                self.desk.tell(Event::Withdrawn);
                return finish(stream, 403, b"");
            }
        }
        let total = offer.size();
        let ready = Landing::new().and_then(|landing| {
            let session = Session::new(from, offer, Instant::now(), || self.secret())?;
            Ok((session.accepted()?, session, landing))
        });
        let (accepted, session, landing) = match ready {
            Ok(ready) => ready,
            Err(err) => {
                self.desk.free();
                self.desk.tell(Event::Over(Over {
                    landed: Vec::new(),
                    came: 0,
                    of: 0,
                    stopped: false,
                    why: Some(err.to_string()),
                }));
                return finish(stream, 500, b"");
            }
        };
        self.desk.take(session, landing, total);
        if finish(stream, 200, &accepted).log_err().is_none() {
            self.desk.stop();
        }
        self.desk.see_through();
        Ok(())
    }

    fn secret(&self) -> io::Result<String> {
        let mut bytes = [0; 16];
        (self.provider.secure_random.fill(&mut bytes))
            .map_err(|_| io::Error::other("no random numbers"))?;
        Ok(hex(&bytes))
    }

    fn upload(&self, head: &Head, mut stream: BufReader<Stream>, from: Ipv4Addr) -> io::Result<()> {
        let socket = &stream.get_ref().sock;
        socket.set_read_timeout(Some(STALLED))?;
        let begun = (head.asked("fileId").zip(head.asked("token")))
            .and_then(|file| (self.desk).begin(from, head.asked("sessionId"), file, socket));
        let Some((coming, landing)) = begun else {
            return finish(stream.into_inner(), 403, b"");
        };
        let at = coming.at;
        let came = self.receive(&coming, &landing, head.body(&mut stream));
        // The transfer ends with its last file, and then the landing is wanted whole.
        drop(landing);
        if let Err(Some(why)) = &came {
            log(&format!("localsend: {why}"));
        }
        let status = if came.is_ok() { 200 } else { 500 };
        self.desk.end(at, came);
        finish(stream.into_inner(), status, b"")
    }

    /// Write the file; if it isn't whole, there is nothing of it left. The error says what went
    /// wrong here, if it was here.
    fn receive(
        &self,
        coming: &Coming,
        landing: &Mutex<Landing>,
        mut from: impl Read,
    ) -> Result<(), Option<String>> {
        let name = coming.parts.last().map_or("", String::as_str);
        let here = |err: io::Error| Some(format!("Couldn't save {name}: {err}"));
        let (target, mut file) = open(landing)
            .and_then(|mut landing| landing.claim(&coming.parts))
            .map_err(here)?;
        let mut piece = vec![0; PIECE];
        let mut left = coming.size;
        let written = loop {
            let read = match from.read(&mut piece) {
                Ok(0) if left == 0 => break file.flush().map_err(here),
                Ok(read) if read > 0 && read as u64 <= left => read,
                // Shorter or longer than it said, or cut off.
                Ok(_) | Err(_) => break Err(None),
            };
            if let Err(err) = file.write_all(&piece[..read]) {
                break Err(here(err));
            }
            left -= read as u64;
            if !self.desk.through(read) {
                break Err(None);
            }
        };
        drop(file);
        match (written, open(landing)) {
            (Ok(()), Ok(mut landing)) => {
                landing.keep(target);
                Ok(())
            }
            (Ok(()), Err(err)) => {
                target.discard();
                Err(here(err))
            }
            (Err(why), _) => {
                target.discard();
                Err(why)
            }
        }
    }
}

fn read_whole(head: &Head, stream: &mut BufReader<Stream>) -> io::Result<Vec<u8>> {
    let mut body = Vec::new();
    let mut from = head.body(stream);
    (&mut from).take(MAX_REQUEST).read_to_end(&mut body)?;
    if from.read(&mut [0])? > 0 {
        return Err(io::Error::other("a request too long"));
    }
    Ok(body)
}

/// Whether the other end closed the connection it waits on.
fn hung_up(stream: &mut Stream) -> bool {
    if stream.sock.set_nonblocking(true).is_err() {
        return true;
    }
    let read = stream.read(&mut [0]);
    let waits = matches!(read, Err(err) if err.kind() == io::ErrorKind::WouldBlock);
    stream.sock.set_nonblocking(false).is_err() || !waits
}

/// Answer, and close.
fn finish(mut stream: Stream, status: u16, body: &[u8]) -> io::Result<()> {
    stream.write_all(response(status, body.len()).as_bytes())?;
    stream.write_all(body)?;
    stream.conn.send_close_notify();
    stream.flush()?;
    if status >= 400 {
        // Closed with something unread, a connection is reset, and the answer lost with it.
        stream.sock.shutdown(Shutdown::Write)?;
        stream.sock.set_read_timeout(Some(PAUSE))?;
        io::copy(&mut (&stream.sock).take(PIECE as u64), &mut io::sink()).ok();
    }
    Ok(())
}

/// Takes any certificate a sender has, but only if it is its own: it must sign with its key.
#[derive(Debug)]
struct Shown {
    provider: Arc<CryptoProvider>,
}

impl ClientCertVerifier for Shown {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn client_auth_mandatory(&self) -> bool {
        false
    }

    fn verify_client_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        Ok(ClientCertVerified::assertion())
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
