//! Reading the text on a picture with the reader Windows has built in, on this PC. It reads the
//! languages of the user's Windows whose text recognition is installed, which comes with a language.

use model::screen_text::{Alone, Grey, Word};
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

use crate::log::LogErr;

/// What to say when Windows has no reader for any of the user's languages.
const MISSING: &str = "Windows has no text recognition for your languages";

/// The longest side of a picture [`read`] takes, in pixels.
pub fn most() -> u32 {
    OcrEngine::MaxImageDimension().unwrap_or(2600)
}

/// Whether there is a reader, or what to tell the user. Call inside [`super::with_mta`].
pub fn check() -> Result<(), String> {
    engine().map(drop)
}

/// The words on `picture`, dark on light, a list for each line of them. Blocking: call it from a
/// worker thread, inside [`super::with_mta`].
pub fn read(picture: &Grey) -> Result<Vec<Vec<Word>>, String> {
    let engine = engine()?;
    let mut lines =
        recognize(&engine, picture).map_err(|err| format!("Windows couldn't read it: {err}"))?;
    // It leaves out a brace or a digit that stands alone.
    if let Some(alone) = Alone::on(picture, &lines)
        && alone.picture.width.max(alone.picture.height) <= most()
        && let Some(again) = recognize(&engine, &alone.picture).log_err()
    {
        lines.extend(alone.found(again));
    }
    Ok(lines)
}

/// The user's languages in their order, else any that can be read.
fn engine() -> Result<OcrEngine, String> {
    OcrEngine::TryCreateFromUserProfileLanguages()
        .or_else(|_| {
            let language = OcrEngine::AvailableRecognizerLanguages()?.GetAt(0)?;
            OcrEngine::TryCreateFromLanguage(&language)
        })
        .map_err(|_| MISSING.into())
}

fn recognize(engine: &OcrEngine, picture: &Grey) -> windows::core::Result<Vec<Vec<Word>>> {
    let writer = DataWriter::new()?;
    writer.WriteBytes(&picture.pixels)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &writer.DetachBuffer()?,
        BitmapPixelFormat::Gray8,
        picture.width as i32,
        picture.height as i32,
    )?;
    let mut lines = Vec::new();
    for line in engine.RecognizeAsync(&bitmap)?.join()?.Lines()? {
        let mut words = Vec::new();
        for word in line.Words()? {
            let place = word.BoundingRect()?;
            words.push(Word {
                text: word.Text()?.to_string_lossy(),
                left: place.X,
                top: place.Y,
                width: place.Width,
                height: place.Height,
            });
        }
        lines.push(words);
    }
    Ok(lines)
}
