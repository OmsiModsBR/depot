//! Saving a player's screenshot: the picture is compressed and written on a thread of its
//! own, so the frame that took it does not wait for the file.
//!
//! The picture is compressed with the PNG encoder's balanced level (zlib level 6), a quarter
//! to a third smaller than the fast level, and the alpha channel is dropped when every pixel
//! is opaque (a window's picture always is). At 3440x1440 that takes about a second, which on
//! the frame's own thread would be a visible stall; on its own thread at a lower priority the
//! game goes on while it is written. The file is first written under a temporary name and
//! renamed when complete, so the loading screen never lists a half-written picture.

use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder};

/// The picture `rgba` (`w` x `h`, 8 bits a channel) as a compressed PNG: RGB when every
/// pixel is opaque, RGBA otherwise.
pub fn encode_png(w: u32, h: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let encoder =
        PngEncoder::new_with_quality(&mut out, CompressionType::Default, FilterType::Adaptive);
    let result = if rgba.chunks_exact(4).all(|p| p[3] == u8::MAX) {
        let rgb: Vec<u8> = rgba
            .chunks_exact(4)
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        encoder.write_image(&rgb, w, h, ExtendedColorType::Rgb8)
    } else {
        encoder.write_image(rgba, w, h, ExtendedColorType::Rgba8)
    };
    result.map_err(|e| e.to_string())?;
    Ok(out)
}

/// The picture compressed into `path`: written whole under a temporary name next to it,
/// then renamed, so nobody reads a half-written file.
pub fn write_png(path: &Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    let png = encode_png(w, h, rgba)?;
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    std::fs::write(&part, &png)
        .and_then(|()| std::fs::rename(&part, path))
        .map_err(|e| {
            let _ = std::fs::remove_file(&part);
            e.to_string()
        })
}

/// The screenshots still being written, each on its thread.
#[derive(Default)]
pub struct ShotSaves {
    pending: Vec<JoinHandle<(PathBuf, Result<(), String>)>>,
}

impl ShotSaves {
    /// Write the picture into `path` on a thread of its own.
    pub fn start(&mut self, path: PathBuf, w: u32, h: u32, rgba: Vec<u8>) {
        let spawned = std::thread::Builder::new()
            .name("screenshot".into())
            .spawn(move || {
                crate::core::threads::lower_thread_priority();
                let result = write_png(&path, w, h, &rgba);
                (path, result)
            });
        match spawned {
            Ok(handle) => self.pending.push(handle),
            Err(e) => log::warn!("screenshot: no thread to write it on: {e}"),
        }
    }

    /// The screenshots written (or failed) since the last call, each with its path.
    pub fn finished(&mut self) -> Vec<(PathBuf, Result<(), String>)> {
        let (done, pending) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(|h| h.is_finished());
        self.pending = pending;
        done.into_iter().filter_map(Self::join).collect()
    }

    /// Wait for every screenshot still being written (the game is closing: a thread left
    /// running would end with the process and leave the picture unwritten).
    pub fn wait(&mut self) -> Vec<(PathBuf, Result<(), String>)> {
        std::mem::take(&mut self.pending)
            .into_iter()
            .filter_map(Self::join)
            .collect()
    }

    fn join(
        handle: JoinHandle<(PathBuf, Result<(), String>)>,
    ) -> Option<(PathBuf, Result<(), String>)> {
        handle
            .join()
            .map_err(|_| log::warn!("screenshot: the thread writing it panicked"))
            .ok()
    }
}
