# LocalSend

Decisions behind [sending with LocalSend](../user/localsend.md) (`src/localsend/`, the protocol's rules in
`crates/model/src/localsend.rs`).

- **It asks addresses, not multicast.** LocalSend announces itself by multicast, but hearing the answers takes an
  open port, and for that Windows' firewall puts up a prompt. Asking each address of the /24 around ours for its
  `info` is LocalSend's own fallback and only makes outgoing connections. It runs only while the device list is
  open.
- **HTTPS only, with a certificate of our own.** Current versions refuse a sender without a client certificate, or
  whose offer names another fingerprint than that certificate's. It is made once and kept in `localsend.pem`, so a
  device that marked breve as a favourite knows it again.
- **A fingerprint is the identity.** Every certificate is self-signed, so none is checked against an authority. The one
  seen when a device was found is the only one accepted when files are sent to it.
- **rustls, in the one place it is needed.** Neither WinHTTP nor `curl` both presents a certificate made at run time
  and pins a self-signed one the same way on every system. Its *ring* provider is deprecated in favour of one that
  builds a large C library for post-quantum key exchange, which no LocalSend offers. Everything else over https
  still goes through the system's client.
- **An offer waits without a timeout**, since a person answers it. Cancelling shuts the socket and also posts a
  `cancel` without a session, because older versions don't notice the hang-up.
