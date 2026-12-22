//! This computer's IPv4 addresses coming and going, from the kernel's routing socket.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

/// `if_addrs` has a notifier of its own, but on Linux it hears of the devices only, and a network's
/// address comes well after its device is up.
pub struct Changes(OwnedFd);

impl Changes {
    pub fn new() -> io::Result<Changes> {
        // SAFETY: a plain call; the descriptor it returns is ours alone.
        let raw = unsafe {
            libc::socket(
                libc::AF_NETLINK,
                libc::SOCK_RAW | libc::SOCK_CLOEXEC,
                libc::NETLINK_ROUTE,
            )
        };
        if raw < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: just opened, and owned by nothing else.
        let socket = unsafe { OwnedFd::from_raw_fd(raw) };
        // SAFETY: all zeroes is a valid address.
        let mut address: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
        address.nl_family = libc::AF_NETLINK as libc::sa_family_t;
        address.nl_groups = libc::RTMGRP_IPV4_IFADDR as u32;
        // SAFETY: `address` is a whole `sockaddr_nl`, as the length says.
        let bound = unsafe {
            libc::bind(
                socket.as_raw_fd(),
                (&raw const address).cast(),
                size_of::<libc::sockaddr_nl>() as libc::socklen_t,
            )
        };
        if bound < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Changes(socket))
    }

    /// Block until an address may have changed.
    pub fn wait(&mut self) -> io::Result<()> {
        let mut message = [0_u8; 4096];
        loop {
            // SAFETY: the kernel writes at most the buffer's length into it.
            let read = unsafe {
                libc::recv(
                    self.0.as_raw_fd(),
                    message.as_mut_ptr().cast(),
                    message.len(),
                    0,
                )
            };
            let failed = io::Error::last_os_error();
            match failed.raw_os_error() {
                _ if read >= 0 => return Ok(()),
                Some(libc::EINTR) => {}
                // More changed than it could keep: a change all the same.
                Some(libc::ENOBUFS) => return Ok(()),
                Some(_) | None => return Err(failed),
            }
        }
    }
}
