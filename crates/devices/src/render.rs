//! Turning a model into the `model.glb` breve draws its turntable from (Blender runs
//! `devices/export.py`), and previewing that turntable as breve draws it.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use image::imageops;
use image::{ImageFormat, RgbaImage};
use model::headset::Form;
use model::headset::render::{Model, Turntable};
use model::headset::spin::FRAMES;

/// A preview's frames to a row, and their size unless one is given: about the card's at 200%.
const COLUMNS: u32 = 12;
const SIZE: u32 = 112;

fn devices() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../devices")
}

/// `BLENDER`, else `blender` on `PATH`, else Blender's own installer's folder.
fn blender() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("BLENDER") {
        return Ok(path.into());
    }
    let on_path = std::env::var_os("PATH").into_iter().flat_map(|path| {
        std::env::split_paths(&path)
            .map(|dir| dir.join("blender.exe"))
            .collect::<Vec<_>>()
    });
    let installed = std::fs::read_dir(r"C:\Program Files\Blender Foundation")
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join("blender.exe"));
    on_path
        .chain(installed)
        .find(|path| path.is_file())
        .ok_or_else(|| "no Blender: install it, or set BLENDER to blender.exe".to_owned())
}

fn run_blender(script: &Path, args: &[&Path]) -> Result<(), String> {
    let mut command = Command::new(blender()?);
    command
        .args(["--background", "--factory-startup", "--python"])
        .arg(script);
    if !args.is_empty() {
        command.arg("--").args(args);
    }
    let output = command.output().map_err(|err| err.to_string())?;
    let log = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() || log.contains("Traceback") {
        return Err(format!("{} failed:\n{log}", script.display()));
    }
    Ok(())
}

/// `folder/model.blend` into the `folder/model.glb` breve draws.
pub fn render(folder: &Path) -> Result<(), String> {
    let model = folder.join("model.blend");
    if !model.is_file() {
        return Err(format!("no model.blend in {}", folder.display()));
    }
    export(&model, folder)
}

/// A model.blend or a generic shape's module into `out/model.glb`.
fn export(source: &Path, out: &Path) -> Result<(), String> {
    let glb = out.join("model.glb");
    run_blender(&devices().join("export.py"), &[source, &glb])?;
    println!("{}", glb.display());
    Ok(())
}

/// `model` drawn as breve draws it, the whole turn in one sheet, `size` px a frame.
pub fn preview(model: &Path, out: &Path, size: Option<&String>) -> Result<(), String> {
    let size = match size {
        Some(size) => size
            .parse()
            .map_err(|_| format!("not a size in px: {size}"))?,
        None => SIZE,
    };
    let bytes = std::fs::read(model).map_err(|err| format!("{}: {err}", model.display()))?;
    let parsed = Model::parse(&bytes).map_err(|err| format!("{}: {err}", model.display()))?;
    let started = Instant::now();
    let frames = Turntable::new(parsed).frames(0..FRAMES, size);
    println!("{FRAMES} frames at {size} px in {:?}", started.elapsed());
    let rows = (FRAMES as u32).div_ceil(COLUMNS);
    let mut sheet = RgbaImage::new(COLUMNS * size, rows * size);
    for (index, frame) in frames.into_iter().enumerate() {
        let frame = RgbaImage::from_raw(size, size, frame).ok_or("a frame of the wrong size")?;
        let (column, row) = (index as u32 % COLUMNS, index as u32 / COLUMNS);
        imageops::replace(
            &mut sheet,
            &frame,
            (column * size).into(),
            (row * size).into(),
        );
    }
    sheet
        .save_with_format(out, ImageFormat::Png)
        .map_err(|err| format!("{}: {err}", out.display()))?;
    println!("{}", out.display());
    Ok(())
}

/// Export each generic shape, or only `only`, from its module (`devices/generic/over_ear.py`
/// for `over-ear`) into `devices/generic/<shape>/model.glb`.
pub fn generic(only: Option<&str>) -> Result<(), String> {
    let generic = devices().join("generic");
    let forms: Vec<Form> = match only {
        Some(slug) => vec![
            Form::ALL
                .into_iter()
                .find(|form| form.slug() == slug)
                .ok_or_else(|| {
                    format!("no shape {slug:?}: stem-buds, buds, over-ear or speaker")
                })?,
        ],
        None => Form::ALL.to_vec(),
    };
    forms.iter().try_for_each(|form| {
        let module = generic.join(format!("{}.py", form.slug().replace('-', "_")));
        let out = generic.join(form.slug());
        std::fs::create_dir_all(&out).map_err(|err| err.to_string())?;
        export(&module, &out)
    })
}
