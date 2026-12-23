//! The scripts KWin runs for breve, handed over on the session bus (`org.kde.kwin.Scripting`),
//! which any program may. One stays for as long as the kit is on: it has the key as a shortcut of
//! KWin's, and tells what is in front as it goes down (`arrange.js`). The other puts a window in
//! its place and is gone (`place.js`).

use std::path::PathBuf;
use std::time::Duration;

use zbus::Message;
use zbus::blocking::connection::Builder;
use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::message::Type;

use crate::log::LogErr;
use model::arrange::kwin::Order;

const LISTENER: &str = "breve-arrange";
const PLACER: &str = "breve-arrange-place";
/// KWin answers within milliseconds; this is for one that stops answering.
const TIMEOUT: Duration = Duration::from_secs(2);

type Failed = Box<dyn std::error::Error + Send + Sync>;

#[derive(Clone)]
pub(super) struct Link(Connection);

impl Link {
    pub fn new() -> Result<Self, Failed> {
        let connection = Builder::session()?.method_timeout(TIMEOUT).build()?;
        Ok(Self(connection))
    }

    /// Have KWin tell of the key, and give what it tells, until [`Link::close`].
    pub fn listen(&self) -> Result<impl Iterator<Item = String> + use<>, Failed> {
        // Before the script runs, so a press right after isn't missed.
        let messages = MessageIterator::from(&self.0);
        let address = self.0.unique_name().ok_or("no name on the session bus")?;
        // Left behind by a breve that was killed.
        self.unload(LISTENER)?;
        self.run(
            LISTENER,
            &include_str!("arrange.js").replace("ADDRESS", address),
        )?;
        let connection = self.0.clone();
        Ok((messages.map_while(Result::ok)).filter_map(move |message| told(&connection, &message)))
    }

    /// Take the key back from KWin and end [`Link::listen`]'s messages.
    pub fn close(self) {
        self.unload(LISTENER).log_err();
        self.0.close().log_err();
    }

    pub fn place(&self, order: &Order) -> Result<(), Failed> {
        let order = serde_json::to_string(order)?;
        self.unload(PLACER)?;
        self.run(PLACER, &include_str!("place.js").replace("ORDER", &order))?;
        self.unload(PLACER)
    }

    fn scripting(&self) -> zbus::Result<Proxy<'static>> {
        Proxy::new(
            &self.0,
            "org.kde.KWin",
            "/Scripting",
            "org.kde.kwin.Scripting",
        )
    }

    fn unload(&self, name: &str) -> Result<(), Failed> {
        self.scripting()?
            .call_method("unloadScript", &(name,))
            .map(|_| ())
            .map_err(Failed::from)
    }

    /// KWin reads a script from a file, and answers once it has run.
    fn run(&self, name: &str, source: &str) -> Result<(), Failed> {
        let folder = std::env::var_os("XDG_RUNTIME_DIR").ok_or("no XDG_RUNTIME_DIR")?;
        let file = PathBuf::from(folder).join(format!("{name}.js"));
        std::fs::write(&file, source)?;
        let path = file.to_str().ok_or("a runtime folder with no plain name")?;
        let id: i32 = self.scripting()?.call("loadScript", &(path, name))?;
        let script = format!("/Scripting/Script{id}");
        Proxy::new(&self.0, "org.kde.KWin", script, "org.kde.kwin.Script")?
            .call_method("run", &())?;
        Ok(())
    }
}

/// What the script told in `message`, if it is one of its calls.
fn told(connection: &Connection, message: &Message) -> Option<String> {
    let header = message.header();
    let member = header.member()?;
    if header.message_type() != Type::MethodCall || member.as_str() != "Held" {
        return None;
    }
    connection.reply(&header, &()).log_err();
    message.body().deserialize().log_err()
}
