# breve on Coffee

An experiment: breve rebuilt from first principles on [Coffee](https://github.com/Cafekery/Coffee) instead of GPUI. It is
a workspace of its own, and nothing in the app that ships uses it.

The notch with its files, kits and settings, the launcher and clipboard history are rebuilt. The rest of breve is not.

It runs in a browser only, over a desktop that is a picture. The public Coffee draws on macOS, iOS and the web, and has no
Linux or Windows backend.

## How it is built

- **`core`** is breve with its pixels and its operating system taken out. The system reports an `Event`, the person does
  an `Act`, time passes (`App::tick`), and out come the `Ask`s the system has to carry out and the state to draw. It reads no
  clock and starts no timer or thread: each tick answers when it needs the next one (`Pulse`), and at rest that is never.
- **`ui`** draws that state and turns presses into acts. Its `Host` trait is all it knows of a system. The notch's window
  is a stage that never changes size; only the shape on it springs.
- **`web`** is a stand-in `Host` with made-up music, files and weather, and the page that shows it.

breve's rules come from `crates/model`, unchanged. The notch keeps breve's own springs: a Coffee transition starts from a
standstill each time its target changes, which shows when a closing notch is caught and opened again.

A port to Linux or Windows is a new `Host` and a backend of Coffee's for that system.

## Running it

```sh
rustup target add wasm32-wasip1
coffee/web/build.sh
python3 -m http.server 8080 --bind 127.0.0.1 --directory coffee/target/page
```

On Linux, set `RUSTUP_TOOLCHAIN=stable-x86_64-unknown-linux-gnu`. The core's tests run anywhere, without the page:
`cargo test -p breve-core --target <your system's target>`, from this folder.

## Licence

The code here is MIT, like the rest of breve. Coffee is not: it is under PolyForm Perimeter 1.0.1 with terms of its own. They
allow an app like breve, but a released one has to say "Made with Coffee" with a link to <https://instant.coffee> on its page,
and has to keep the line Coffee puts in it. That is at odds with breve's "MIT, permissive dependencies only", so it has to be
decided before anything here is released.
