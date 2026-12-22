//! Looking for devices: every address nearby is asked whether LocalSend answers there. Its own
//! way, a multicast that others answer, needs breve to be reachable, which Windows' firewall
//! asks an administrator about; asking around needs nothing. It goes on only while the list of
//! devices is on screen, since the other person may still be opening LocalSend.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::{self, Thread};
use std::time::Duration;

use async_channel::{Receiver, Sender};

use super::connection::{Client, Wait};
use super::identity::Identity;
use crate::log;
use crate::log::LogErr;
use model::localsend::{Device, INFO, device, neighbours};

/// Addresses asked at once. Nearly all have nobody there and only wait.
const ASKING: usize = 128;
const STACK: usize = 256 * 1024;
const PAUSE: Duration = Duration::from_secs(3);
const WAIT: Wait = Wait {
    connect: Duration::from_millis(800),
    answer: Some(Duration::from_secs(3)),
};

#[derive(Clone, Debug)]
pub struct Found {
    pub host: Ipv4Addr,
    /// Its certificate's, which it is held to when files are sent.
    pub fingerprint: String,
    pub device: Device,
}

/// Dropped, the search ends.
pub struct Search {
    over: Arc<AtomicBool>,
    thread: Option<Thread>,
}

impl Drop for Search {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
        if let Some(thread) = &self.thread {
            thread.unpark();
        }
    }
}

/// Look until the search is dropped; a device may be told of again each time around.
pub fn start() -> (Search, Receiver<Found>) {
    let (found, devices) = async_channel::unbounded();
    let over = Arc::new(AtomicBool::new(false));
    let ended = over.clone();
    let spawned = thread::Builder::new()
        .name("breve-localsend".into())
        .spawn(move || look(&found, &ended));
    let thread = spawned.log_err().map(|handle| handle.thread().clone());
    (Search { over, thread }, devices)
}

fn look(found: &Sender<Found>, over: &AtomicBool) {
    let client = Identity::load()
        .log_err()
        .and_then(|identity| Client::new(&identity, None).log_err());
    let Some(client) = client else {
        return;
    };
    while !over.load(Ordering::Relaxed) {
        let hosts = neighbours(&own_addresses());
        log(&format!("localsend asks {} addresses", hosts.len()));
        let next = AtomicUsize::new(0);
        thread::scope(|scope| {
            for _ in 0..ASKING.min(hosts.len()) {
                let asker = || {
                    while !over.load(Ordering::Relaxed)
                        && let Some(&host) = hosts.get(next.fetch_add(1, Ordering::Relaxed))
                    {
                        if let Some(device) = ask(&client, host) {
                            // The list is gone, and `over` says so.
                            found.try_send(device).ok();
                        }
                    }
                };
                (thread::Builder::new().stack_size(STACK))
                    .spawn_scoped(scope, asker)
                    .log_err();
            }
        });
        if !over.load(Ordering::Relaxed) {
            thread::park_timeout(PAUSE);
        }
    }
}

pub fn own_addresses() -> Vec<Ipv4Addr> {
    (if_addrs::get_if_addrs().log_err().into_iter().flatten())
        .filter_map(|interface| match interface.ip() {
            IpAddr::V4(address) if !address.is_loopback() && !address.is_link_local() => {
                Some(address)
            }
            IpAddr::V4(_) | IpAddr::V6(_) => None,
        })
        .collect()
}

fn ask(client: &Client, host: Ipv4Addr) -> Option<Found> {
    let connection = client.connect(host, WAIT, None).ok()?;
    let fingerprint = connection.fingerprint()?;
    let reply = (connection.send("GET", INFO, "application/json", 0, |_| Ok(()))).ok()?;
    Some(Found {
        host,
        fingerprint,
        device: device(&reply.body).filter(|_| reply.status == 200)?,
    })
}
