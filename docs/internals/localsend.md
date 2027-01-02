# LocalSend

Decisions behind [sending and receiving with LocalSend](../user/localsend.md) (`src/localsend/`, the protocol's rules in
`crates/model/src/localsend/`).

- **Sending asks addresses, not multicast.** LocalSend announces itself by multicast, but hearing the answers takes an
  open port, and for that Windows' firewall puts up a prompt. Asking each address of the /24 around ours for its
  `info` is LocalSend's own fallback and only makes outgoing connections. It runs only while the device list is
  open.
- **HTTPS only, with a certificate of our own.** Current versions refuse a sender without a client certificate, or
  whose offer names another fingerprint than that certificate's. It is made once and kept in `localsend.pem`, so a
  device that marked breve as a favourite knows it again.
- **A fingerprint is the identity.** Every certificate is self-signed, so none is checked against an authority. The one
  seen when a device was found is the only one accepted when files are sent to it.
- **rustls, in the one place it is needed.** Neither WinHTTP nor `curl` both presents a certificate made at run time
  and pins a self-signed one the same way on every system. Everything else over https still goes through the
  system's client.
- **aws-lc-rs, for the post-quantum key exchange.** It offers X25519MLKEM768 first, so traffic recorded today stays
  private from a later quantum computer when the other end offers it too; otherwise the two agree on X25519. It builds
  a large C library with the gcc the build already needs, and on Windows without NASM. The certificate stays ECDSA,
  as LocalSend has no post-quantum one that devices would accept.
- **An offer waits without a timeout**, since a person answers it. Cancelling shuts the socket and also posts a
  `cancel` without a session, because older versions don't notice the hang-up.
- **Receiving is off until turned on**, because it listens: Windows' firewall asks about that, and everyone on the
  network can then make the panel appear. Off, no port is open.
- **Listening costs nothing at idle.** Every thread blocks on its socket. A phone finds us because we answer its
  multicast call, and call out ourselves when we start and when the computer's addresses change. Those are heard from the
  system; `if_addrs`' notifier misses new addresses on Linux, so `os::network` has its own there.
- **A sender is a stranger.** One transfer at a time, asked about first. A file needs its session, a random token and
  the address that asked, comes in once, and has to be as long as it said. Names are made safe for Windows on
  both systems (`model::localsend::receive`), and a sent folder always gets a new one, so nothing merges into what is there.
- **The thread of the offer stays until the transfer is over**, so a sender that goes silent frees the desk for the next one,
  and its half-written file is deleted. Quitting waits for that too.
- **The panel never takes the focus**, unlike the sending one, since it comes by itself.
- **Both panels hold their bottom edge** and grow up as devices are found, in the glass and with the motion of
  [Transform's](transform.md). Their window has room for a full list from the start, so it never resizes.
