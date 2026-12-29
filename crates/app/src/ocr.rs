use anyhow::{Context, Result};
use vibeview_core::ink::Frame;
use vibeview_core::text::Word;
use vibeview_lang::t;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

pub struct Eyes(OcrEngine);

impl Eyes {
    pub fn new() -> Result<Self> {
        Ok(Self(OcrEngine::TryCreateFromUserProfileLanguages().context(t("Windows has no text recognition for your languages"))?))
    }

    pub fn most() -> u32 {
        OcrEngine::MaxImageDimension().unwrap_or(2600)
    }

    pub fn read(&self, pixels: &[u8], wide: u32, high: u32, scale: f32) -> Result<Vec<Word>> {
        let writer = DataWriter::new()?;
        writer.WriteBytes(pixels)?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Bgra8, wide as i32, high as i32)?;
        let found = self.0.RecognizeAsync(&bitmap)?.join()?;
        let mut out = Vec::new();
        for line in found.Lines()? {
            let mut words = Vec::new();
            for word in line.Words()? {
                let area = word.BoundingRect()?;
                let area = Frame::new(area.X / scale, area.Y / scale, area.Width / scale, area.Height / scale);
                words.push(Word { text: word.Text()?.to_string(), area, turn: 0 });
            }
            let whole = words.iter().fold(Frame::NONE, |frame, word| frame.join(word.area));
            words.iter_mut().for_each(|word| (word.area.top, word.area.bottom) = (whole.top, whole.bottom));
            out.extend(words);
        }
        Ok(out)
    }
}
