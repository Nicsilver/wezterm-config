// The GUI subsystem keeps Windows from starting a conhost for every paste;
// the stdout pipe wezterm hands us works either way.
#![windows_subsystem = "windows"]

use std::{
    env, fs,
    io::{self, Write},
    path::Path,
    process::ExitCode,
    time::{Duration, SystemTime},
};

use clipboard_win::{Clipboard, formats, is_format_avail, raw, register_format};
use image::{
    ExtendedColorType, ImageEncoder,
    codecs::png::{CompressionType, FilterType, PngEncoder},
};

// Claude Code keeps referring to the pasted path later in the session, so the
// files can't be deleted right after the paste.
const KEEP: Duration = Duration::from_secs(7 * 24 * 3600);

fn main() -> ExitCode {
    // Excel and friends offer text and a picture of it; text has to win, or
    // copying cells would paste a screenshot.
    if is_format_avail(formats::CF_UNICODETEXT) || is_format_avail(formats::CF_HDROP) {
        return ExitCode::from(1);
    }
    let Some(png) = clipboard_png().or_else(encode_bitmap) else {
        return ExitCode::from(1);
    };
    match save(&png) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::from(2),
    }
}

fn clipboard_png() -> Option<Vec<u8>> {
    let format = register_format("PNG")?.get();
    if !is_format_avail(format) {
        return None;
    }
    let _open = Clipboard::new_attempts(10).ok()?;
    let mut bytes = Vec::new();
    raw::get_vec(format, &mut bytes).ok()?;
    bytes.starts_with(b"\x89PNG").then_some(bytes)
}

fn encode_bitmap() -> Option<Vec<u8>> {
    let img = arboard::Clipboard::new().ok()?.get_image().ok()?;
    let mut png = Vec::new();
    PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Adaptive)
        .write_image(
            &img.bytes,
            img.width as u32,
            img.height as u32,
            ExtendedColorType::Rgba8,
        )
        .ok()?;
    Some(png)
}

fn save(png: &[u8]) -> io::Result<()> {
    let dir = env::temp_dir().join("wezterm-paste");
    fs::create_dir_all(&dir)?;
    remove_old(&dir);
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let path = dir.join(format!("paste-{stamp}.png"));
    fs::write(&path, png)?;
    write!(io::stdout(), "{}", path.display())
}

fn remove_old(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let expired = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > KEEP));
        if expired {
            let _ = fs::remove_file(entry.path());
        }
    }
}
