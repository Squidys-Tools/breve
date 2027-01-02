//! Takes the shaders out of Coffee's own `web/shaders.js`, so that breve keeps no copy of them.

use std::collections::HashMap;
use std::path::PathBuf;
use std::{env, fs};

const FROM: &str = "../framework/web/shaders.js";

type Failure = Box<dyn std::error::Error>;

fn main() -> Result<(), Failure> {
    println!("cargo::rerun-if-changed={FROM}");
    let script = fs::read_to_string(FROM).map_err(|error| {
        format!("{FROM}: {error}. Run coffee/prepare.sh once before building breve")
    })?;
    let pieces = templates(&script);
    let piece = |name: &str| pieces.get(name).ok_or(format!("{FROM} has no `{name}`"));
    let header = piece("header")?;
    let scene = piece("scene")?;
    let whole = |name: &str| -> Result<String, Failure> {
        let mut text = piece(name)?.clone();
        for way in ["in", "out"] {
            let shared = scene.replace("${direction}", way);
            text = text.replace(&format!("${{scene(\"{way}\")}}"), &shared);
        }
        let text = text.replace("${header}", header);
        match text.contains("${") {
            true => Err(format!("{FROM}: `{name}` is put together in a new way").into()),
            false => Ok(text),
        }
    };
    let out = PathBuf::from(env::var("OUT_DIR")?);
    fs::write(
        out.join("scene.vert"),
        part(whole("vertex")?, "p / viewport", "(p - origin) / viewport")?,
    )?;
    let pixel = "vec2(gl_FragCoord.x, viewport.y - gl_FragCoord.y)";
    fs::write(
        out.join("scene.frag"),
        part(whole("fragment")?, pixel, &format!("{pixel} + origin"))?,
    )?;
    Ok(())
}

/// Have a shader draw what is at `origin` on Coffee's canvas at the corner of a window, as a page never has to.
fn part(shader: String, from: &str, to: &str) -> Result<String, Failure> {
    let viewport = "uniform vec2 viewport;";
    match (shader.matches(from).count(), shader.contains(viewport)) {
        (1, true) => Ok(shader
            .replace(viewport, "uniform vec2 viewport, origin;")
            .replace(from, to)),
        _ => Err(format!("{FROM}: a shader no longer says `{from}` once").into()),
    }
}

/// Every `name = `…`` in the script, a function's too, by name.
fn templates(script: &str) -> HashMap<String, String> {
    let mut found = HashMap::new();
    let mut rest = script;
    while let Some((before, after)) = rest.split_once("const ") {
        let _ = before;
        let Some((name, _)) = after.split_once(" =") else {
            break;
        };
        let Some((_, body)) = after.split_once('`') else {
            break;
        };
        let Some((text, tail)) = body.split_once("`;") else {
            break;
        };
        found.insert(name.to_owned(), text.to_owned());
        rest = tail;
    }
    found
}
