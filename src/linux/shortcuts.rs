//! Global shortcuts through the desktop portal (`org.freedesktop.portal.GlobalShortcuts`): KDE,
//! GNOME and Hyprland offer it, and the desktop, not breve, decides the keys, usually asking once.
//! Where there is no such portal (Sway), a key binding of the compositor's own that runs
//! `breve --do clipboard` does the same.

use std::collections::HashMap;

use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::message::Type;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{MatchRule, Message};

use crate::log::{LogErr, log};

const DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const INTERFACE: &str = "org.freedesktop.portal.GlobalShortcuts";

/// A shortcut to ask for: its id, what the desktop shows the user, and the keys it suggests in
/// the portal's spelling (`CTRL+ALT+v`).
pub(crate) struct Shortcut {
    pub id: &'static str,
    pub description: &'static str,
    pub keys: &'static str,
}

/// Ask the portal for `shortcuts` on a thread of its own, and run `pressed` with a shortcut's id
/// each time it is pressed, for as long as breve runs.
pub(crate) fn bind(shortcuts: Vec<Shortcut>, pressed: impl Fn(&str) + Send + 'static) {
    let spawned = std::thread::Builder::new()
        .name("breve-shortcuts".into())
        .spawn(move || {
            if let Err(why) = run(&shortcuts, &pressed) {
                log(&format!("no global shortcuts ({why})"));
            }
        });
    spawned.log_err();
}

fn run(shortcuts: &[Shortcut], pressed: &dyn Fn(&str)) -> Result<(), String> {
    let connection = Connection::session().map_err(|why| why.to_string())?;
    let portal =
        Proxy::new(&connection, DESTINATION, PATH, INTERFACE).map_err(|why| why.to_string())?;
    let session = create_session(&connection, &portal)?;
    let activated = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(INTERFACE)
        .and_then(|rule| rule.member("Activated"))
        .map(|rule| rule.build())
        .map_err(|why| why.to_string())?;
    // Listening before binding, so a press right after is not missed.
    let presses = MessageIterator::for_match_rule(activated, &connection, Some(16))
        .map_err(|why| why.to_string())?;
    bind_shortcuts(&connection, &portal, &session, shortcuts)?;
    log("global shortcuts bound");
    for message in presses {
        let Some(message) = message.log_err() else {
            continue;
        };
        let body = message.body();
        let Ok((from, id, _, _)) =
            body.deserialize::<(OwnedObjectPath, String, u64, HashMap<String, OwnedValue>)>()
        else {
            continue;
        };
        if from == session {
            pressed(&id);
        }
    }
    Ok(())
}

fn create_session(connection: &Connection, portal: &Proxy<'_>) -> Result<OwnedObjectPath, String> {
    let results = request(connection, "breve_session", |mut options| {
        options.insert("session_handle_token", Value::from("breve"));
        portal.call_method("CreateSession", &(options,))
    })?;
    let handle = results.get("session_handle").ok_or("no session handle")?;
    // Portals have sent the handle both as a string and as an object path.
    String::try_from(handle.clone())
        .ok()
        .and_then(|path| OwnedObjectPath::try_from(path).ok())
        .or_else(|| OwnedObjectPath::try_from(handle.clone()).ok())
        .ok_or_else(|| "a session handle that is no path".into())
}

fn bind_shortcuts(
    connection: &Connection,
    portal: &Proxy<'_>,
    session: &OwnedObjectPath,
    shortcuts: &[Shortcut],
) -> Result<(), String> {
    let list: Vec<(&str, HashMap<&str, Value<'_>>)> = shortcuts
        .iter()
        .map(|shortcut| {
            let properties = HashMap::from([
                ("description", Value::from(shortcut.description)),
                ("preferred_trigger", Value::from(shortcut.keys)),
            ]);
            (shortcut.id, properties)
        })
        .collect();
    request(connection, "breve_bind", |options| {
        portal.call_method("BindShortcuts", &(session, &list, "", options))
    })
    .map(|_| ())
}

/// Make a portal request and wait for its answer: the call returns a request object, whose
/// `Response` signal carries the result. Listening starts first, on the path the portal will
/// use, so a quick answer is not missed.
fn request(
    connection: &Connection,
    token: &str,
    call: impl FnOnce(HashMap<&str, Value<'_>>) -> zbus::Result<Message>,
) -> Result<HashMap<String, OwnedValue>, String> {
    let sender = connection
        .unique_name()
        .ok_or("no bus name")?
        .trim_start_matches(':')
        .replace('.', "_");
    let path = format!("{PATH}/request/{sender}/{token}");
    let path = ObjectPath::try_from(path.as_str()).map_err(|why| why.to_string())?;
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.freedesktop.portal.Request")
        .and_then(|rule| rule.member("Response"))
        .and_then(|rule| rule.path(path))
        .map(|rule| rule.build())
        .map_err(|why| why.to_string())?;
    let mut answers = MessageIterator::for_match_rule(rule, connection, Some(1))
        .map_err(|why| why.to_string())?;
    let options = HashMap::from([("handle_token", Value::from(token))]);
    call(options).map_err(|why| why.to_string())?;
    let answer = answers
        .next()
        .ok_or("no answer")?
        .map_err(|why| why.to_string())?;
    let (response, results) = answer
        .body()
        .deserialize::<(u32, HashMap<String, OwnedValue>)>()
        .map_err(|why| why.to_string())?;
    match response {
        0 => Ok(results),
        1 => Err("the user said no".into()),
        _ => Err(format!("the portal answered {response}")),
    }
}
