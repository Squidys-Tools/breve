# breve on Coffee

An experiment: breve rebuilt from first principles on [Coffee](https://github.com/Cafekery/Coffee) instead of GPUI. It is
a workspace of its own, and nothing in the app that ships uses it.

The notch with its files, kits and settings, the launcher, clipboard history, Transform, the stash and the floating
player are rebuilt. The rest of breve is not.

It runs in real windows on Linux, and in a browser page. In both, the music, files, weather and apps it shows are made
up, and Transform's work is too.

## How it is built

- **`core`** is breve with its pixels and its operating system taken out. The system reports an `Event`, the person does
  an `Act`, time passes (`App::tick`), and out come the `Ask`s the system has to carry out and the state to draw. It reads no
  clock and starts no timer or thread: each tick answers when it needs the next one (`Pulse`), and at rest that is never.
- **`ui`** draws that state and turns presses into acts. Its `Host` trait is all it knows of a system. The notch's window
  is a stage that never changes size; only the shape on it springs, and `reach` says which of it takes clicks.
- **`stand`** is the made-up system.
- **`linux`** is the windows: layer surfaces on Wayland, drawn with OpenGL ES.
- **`web`** is the page.

### Coffee on Linux

The Coffee that is public draws on macOS, iOS and the web, and has no Linux or Windows half. Its web half is plain Rust that
draws nothing itself: it hands the page a table of shapes, and asks it for about twenty small things, such as how wide a
word is. So `prepare.sh` fetches Coffee and makes two changes to the copy, which let that half compile on Linux and name what
it asks for. `linux` then does what the page's scripts do on the web:

| On the web | Here |
| --- | --- |
| a canvas and WebGL 2 | a layer surface and OpenGL ES 3, with Coffee's own shaders, read out of the copy as it builds |
| the browser's words | cosmic-text, on textures of breve's own |
| the browser's text field | breve's own, from `crates/model` |
| the browser's pointer, keys, timers and frames | Wayland's |

That half of Coffee has one window, and breve has several. So everything is laid out side by side on one canvas as large as
all of them, and each layer surface shows its part of it (`linux/src/pane.rs`). One that has nothing new in its part is not
drawn again, and the one in the corner is only there while something stands in it.

None of Coffee is kept in this repository. `linux` was written for breve with Coffee's scripts as the guide to what each
call has to do. It is for breve alone: see Licence. When Coffee has a Linux half of its own, `linux` is what goes.

It does not do yet: dragging files in and out, input methods, copying and pasting inside a field, screen readers, and blurring what is behind the glass,
which only the compositor can.

breve's rules come from `crates/model`, unchanged. The notch keeps breve's own springs: a Coffee transition starts from a
standstill each time its target changes, which shows when a closing notch is caught and opened again.

## Running it

Fetch Coffee once, before anything else:

```sh
coffee/prepare.sh
```

On Linux, on a compositor with layer surfaces (Sway, Hyprland, KDE and others, not GNOME), from this folder:

```sh
cargo run --release -p breve-linux --target x86_64-unknown-linux-gnu
```

Move the pointer to the middle of the screen's top edge. Run beside it, as a shortcut of your desktop's can,
`breve-linux launcher`, `clipboard`, `stash` and `player` call those up. `breve-linux i` drops two made-up pictures on the
notch, and `breve-linux transform` then opens Transform on them.

In a browser:

```sh
rustup target add wasm32-wasip1
coffee/web/build.sh
python3 -m http.server 8080 --bind 127.0.0.1 --directory coffee/target/page
```

On Linux, set `RUSTUP_TOOLCHAIN=stable-x86_64-unknown-linux-gnu`. The core's tests run anywhere, without the page:
`cargo test -p breve-core --target <your system's target>`, from this folder.

## Licence

The code here is MIT, like the rest of breve. Coffee is not: it is under PolyForm Perimeter 1.0.1 with terms of its own. They
allow an app like breve, and changes to Coffee for it. They do not allow offering Coffee, or anything made from its code, as
a framework for others, so `linux` must not become one. A released app has to say "Made with Coffee" with a link to <https://instant.coffee> on its page,
and has to keep the line Coffee puts in it. That is at odds with breve's "MIT, permissive dependencies only", so it has to be
decided before anything here is released.
