//! Being found. A device that opens LocalSend calls out to everyone on the network, and whoever
//! wants to be on its list tells it so; breve does, and calls out itself when it starts listening or
//! the networks change, for those that are open already.

use std::io;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Once, OnceLock};
use std::thread;
use std::time::Duration;

use super::super::connection::{Client, Wait};
use super::super::identity::Identity;
use super::super::search::own_addresses;
use super::networks_changed;
use crate::log;
use crate::log::LogErr;
use crate::os::network::Changes;
use model::localsend::PORT;
use model::localsend::receive::{GROUP, REGISTER, caller};

/// A datagram is easily lost, and a network that just came up isn't ready yet.
const CALLS: [Duration; 3] = [
    Duration::from_millis(100),
    Duration::from_millis(500),
    Duration::from_millis(2000),
];
/// Callers answered at once; anyone can call.
const ANSWERING: usize = 8;
const PAUSE: Duration = Duration::from_secs(1);
const WAIT: Wait = Wait {
    connect: Duration::from_secs(2),
    answer: Some(Duration::from_secs(3)),
};

pub struct Beacon {
    socket: UdpSocket,
    /// What is called out, once the certificate it names is there.
    call: OnceLock<Vec<u8>>,
}

impl Beacon {
    pub fn new() -> io::Result<Beacon> {
        let beacon = Beacon {
            socket: UdpSocket::bind((Ipv4Addr::UNSPECIFIED, PORT))?,
            call: OnceLock::new(),
        };
        beacon.join();
        Ok(beacon)
    }

    /// Hear the callers on every network there is now.
    pub fn join(&self) {
        for own in own_addresses() {
            // A network that went and came back has to be joined again.
            self.socket.leave_multicast_v4(&GROUP, &own).ok();
            self.socket.join_multicast_v4(&GROUP, &own).log_err();
        }
    }

    pub fn call_with(&self, call: Vec<u8>) {
        if self.call.set(call).is_ok() {
            self.call();
        }
    }

    /// Call out on every network.
    pub fn call(&self) {
        let Some(call) = self.call.get().cloned() else {
            return;
        };
        let calling = move || {
            for wait in CALLS {
                thread::sleep(wait);
                for own in own_addresses() {
                    // Sent from its address, it goes out on that network.
                    (UdpSocket::bind((own, 0)))
                        .and_then(|socket| socket.send_to(&call, (GROUP, PORT)))
                        .log_err();
                }
            }
        };
        (thread::Builder::new().name("breve-localsend-call".into()))
            .spawn(calling)
            .log_err();
    }

    /// End a [`Beacon::listen`] that is over.
    pub fn wake(&self) {
        (UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)))
            .and_then(|socket| socket.send_to(&[], (Ipv4Addr::LOCALHOST, PORT)))
            .log_err();
    }

    /// Tell each caller of us, until `over`. `said` is what we say.
    pub fn listen(&self, identity: &Arc<Identity>, said: &[u8], over: &AtomicBool) {
        let own = identity.fingerprint();
        let answering = Arc::new(AtomicUsize::new(0));
        let mut datagram = [0; 4096];
        while !over.load(Ordering::SeqCst) {
            let (length, from) = match self.socket.recv_from(&mut datagram) {
                Ok(heard) => heard,
                Err(err) => {
                    log(&format!("localsend beacon: {err}"));
                    thread::sleep(PAUSE);
                    continue;
                }
            };
            let IpAddr::V4(host) = from.ip() else {
                continue;
            };
            let Some(fingerprint) = caller(&datagram[..length], &own) else {
                continue;
            };
            if answering.load(Ordering::Relaxed) >= ANSWERING {
                continue;
            }
            let (identity, said, answered) = (identity.clone(), said.to_vec(), answering.clone());
            answering.fetch_add(1, Ordering::Relaxed);
            let answer = move || {
                // It may have closed again.
                if answer(&identity, host, fingerprint, &said)
                    .log_err()
                    .is_some()
                {
                    log(&format!("localsend told {host} of us"));
                }
                answered.fetch_sub(1, Ordering::Relaxed);
            };
            let spawned = (thread::Builder::new().name("breve-localsend-answer".into()))
                .spawn(answer)
                .log_err();
            if spawned.is_none() {
                answering.fetch_sub(1, Ordering::Relaxed);
            }
        }
    }
}

fn answer(identity: &Identity, host: Ipv4Addr, caller: String, said: &[u8]) -> io::Result<()> {
    let client = Client::new(identity, Some(caller)).map_err(io::Error::other)?;
    client.connect(host, WAIT, None)?.send(
        "POST",
        REGISTER,
        "application/json",
        said.len() as u64,
        |out| out.write_all(said),
    )?;
    Ok(())
}

/// Hear of every change of the networks from now on. The thread can't be woken, so there is one for
/// good, once receiving was first on.
pub fn watch_networks() {
    static WATCHING: Once = Once::new();
    WATCHING.call_once(|| {
        let watch = || {
            let Some(mut changes) = Changes::new().log_err() else {
                return;
            };
            let mut known = own_addresses();
            while changes.wait().log_err().is_some() {
                // A lease that was only renewed is no change.
                let own = own_addresses();
                if own != known {
                    known = own;
                    networks_changed();
                }
            }
        };
        (thread::Builder::new().name("breve-localsend-networks".into()))
            .spawn(watch)
            .log_err();
    });
}
