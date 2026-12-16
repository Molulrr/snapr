//! Texterkennung über die in Windows eingebaute OCR (Windows.Media.Ocr).
//! Offline, kostenlos, nutzt die Sprachen des Benutzerprofils.

use serde::Serialize;

/// Ein erkanntes Wort mit Position (Bild-Pixel).
#[derive(Clone, Serialize)]
pub struct Word {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Zeilennummer (für zusammenhängende Treffer wie IBAN oder Telefonnummern)
    pub line: u32,
}

pub struct OcrOut {
    pub text: String,
    pub words: Vec<Word>,
}

/// Text in einem RGBA-Bild erkennen.
pub fn recognize(width: u32, height: u32, rgba: &[u8]) -> Result<OcrOut, String> {
    if width == 0 || height == 0 {
        return Ok(OcrOut {
            text: String::new(),
            words: Vec::new(),
        });
    }
    // Eigener Thread: WinRT braucht ein initialisiertes (MTA-)COM-Apartment.
    let data = rgba.to_vec();
    std::thread::spawn(move || imp::recognize(width, height, data))
        .join()
        .map_err(|_| "Texterkennung abgestürzt".to_string())?
}

#[cfg(windows)]
mod imp {
    use super::{OcrOut, Word};
    use image::imageops::FilterType;
    use image::RgbaImage;
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    pub fn recognize(width: u32, height: u32, rgba: Vec<u8>) -> Result<OcrOut, String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        run(width, height, rgba).map_err(|e| format!("Texterkennung nicht verfügbar: {e}"))
    }

    fn run(width: u32, height: u32, rgba: Vec<u8>) -> windows::core::Result<OcrOut> {
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
        let max = OcrEngine::MaxImageDimension().unwrap_or(2600).max(800) as f32;

        // Kleine Bildschirmschrift wird deutlich besser erkannt, wenn man hochskaliert.
        let longest = width.max(height) as f32;
        let mut factor = if longest * 2.0 <= max && (width as u64 * height as u64) < 2_500_000 {
            2.0
        } else {
            1.0
        };
        if longest * factor > max {
            factor = max / longest;
        }
        let (tw, th) = (
            ((width as f32 * factor).round() as u32).max(1),
            ((height as f32 * factor).round() as u32).max(1),
        );
        let mut pixels = if (tw, th) == (width, height) {
            rgba
        } else {
            match RgbaImage::from_raw(width, height, rgba) {
                Some(img) => image::imageops::resize(&img, tw, th, FilterType::Triangle).into_raw(),
                None => return Ok(empty()),
            }
        };
        // RGBA -> BGRA
        for px in pixels.chunks_exact_mut(4) {
            px.swap(0, 2);
        }

        let writer = DataWriter::new()?;
        writer.WriteBytes(&pixels)?;
        let buffer = writer.DetachBuffer()?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &buffer,
            BitmapPixelFormat::Bgra8,
            tw as i32,
            th as i32,
        )?;
        let result = engine.RecognizeAsync(&bitmap)?.get()?;

        let mut text = String::new();
        let mut words = Vec::new();
        let lines = result.Lines()?;
        for li in 0..lines.Size()? {
            let line = lines.GetAt(li)?;
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&line.Text()?.to_string());
            let ws = line.Words()?;
            for wi in 0..ws.Size()? {
                let word = ws.GetAt(wi)?;
                let r = word.BoundingRect()?;
                words.push(Word {
                    text: word.Text()?.to_string(),
                    x: r.X / factor,
                    y: r.Y / factor,
                    w: r.Width / factor,
                    h: r.Height / factor,
                    line: li,
                });
            }
        }
        Ok(OcrOut { text, words })
    }

    fn empty() -> OcrOut {
        OcrOut {
            text: String::new(),
            words: Vec::new(),
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::OcrOut;

    pub fn recognize(_width: u32, _height: u32, _rgba: Vec<u8>) -> Result<OcrOut, String> {
        Err("Texterkennung gibt es nur unter Windows".into())
    }
}
