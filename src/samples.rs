//! Loading drum samples from disk (WAV, AIFF, MP3) and sharing them with the
//! audio thread.

use crate::NUM_TRACKS;
use parking_lot::{Mutex, RwLock};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Longest sample kept, in seconds. Drum hits are short; this guards against
/// someone picking a whole song.
const MAX_SECONDS: usize = 30;

pub struct Sample {
    /// Mono audio at `rate`.
    pub data: Vec<f32>,
    pub rate: f32,
    pub path: String,
    pub name: String,
    /// 64 peak values (0..1) for drawing the waveform.
    pub peaks: Vec<f32>,
}

/// Decode an audio file to mono f32.
pub fn load(path: &Path) -> Result<Sample, String> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::DecoderOptions;
    use symphonia::core::errors::Error;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    let file = std::fs::File::open(path).map_err(|e| format!("Can't open file: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|_| "Not a WAV, AIFF or MP3 file".to_string())?;
    let mut format = probed.format;
    let track = format.default_track().ok_or("No audio in this file")?;
    let id = track.id;
    let rate = track.codec_params.sample_rate.unwrap_or(44100) as f32;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|_| "This audio format isn't supported".to_string())?;

    let limit = rate as usize * MAX_SECONDS;
    let mut data = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(_)) | Err(Error::ResetRequired) => break,
            Err(e) => return Err(format!("Can't read file: {e}")),
        };
        if packet.track_id() != id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(buf) => {
                let spec = *buf.spec();
                let ch = spec.channels.count().max(1);
                let mut sb = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
                sb.copy_interleaved_ref(buf);
                for frame in sb.samples().chunks(ch) {
                    data.push(frame.iter().sum::<f32>() / ch as f32);
                }
            }
            Err(Error::DecodeError(_)) => continue,
            Err(e) => return Err(format!("Can't decode file: {e}")),
        }
        if data.len() >= limit {
            data.truncate(limit);
            break;
        }
    }
    if data.is_empty() {
        return Err("No audio in this file".into());
    }

    let chunk = data.len().div_ceil(64).max(1);
    let mut peaks: Vec<f32> = data.chunks(chunk).map(|c| c.iter().fold(0f32, |m, x| m.max(x.abs()))).collect();
    let max = peaks.iter().cloned().fold(0f32, f32::max).max(1e-6);
    peaks.iter_mut().for_each(|p| *p /= max);

    Ok(Sample {
        data,
        rate,
        path: path.to_string_lossy().into_owned(),
        name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        peaks,
    })
}

/// Ask the user for an audio file. Blocks, so call it from a background thread.
/// Returns `Ok(None)` if they cancel.
///
/// On macOS the chooser runs in a separate helper process (osascript), so it
/// never touches Live's own windows or application state. Opening a native
/// panel from inside the plugin is what crashed Live.
pub fn choose_file(prompt: &str) -> Result<Option<PathBuf>, String> {
    #[cfg(target_os = "macos")]
    {
        let prompt = prompt.replace(['"', '\\'], "");
        let out = std::process::Command::new("/usr/bin/osascript")
            .args([
                "-e",
                "activate",
                "-e",
                &format!("set f to choose file with prompt \"{prompt}\" of type {{\"public.audio\"}}"),
                "-e",
                "POSIX path of f",
            ])
            .output()
            .map_err(|e| format!("Can't open the file chooser: {e}"))?;
        if out.status.success() {
            let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Ok((!path.is_empty()).then(|| PathBuf::from(path)));
        }
        let err = String::from_utf8_lossy(&out.stderr);
        if err.contains("-128") {
            return Ok(None); // cancelled
        }
        Err(format!("File chooser failed: {}", err.trim()))
    }
    #[cfg(not(target_os = "macos"))]
    {
        if let Ok(p) = std::env::var("EUCLID_TEST_SAMPLE") {
            return Ok(Some(PathBuf::from(p)));
        }
        Ok(rfd::FileDialog::new()
            .set_title(prompt)
            .add_filter("Audio", &["wav", "wave", "aif", "aiff", "mp3"])
            .pick_file())
    }
}

/// Samples currently loaded per track, plus loading state for the GUI.
#[derive(Default)]
pub struct SampleSlots {
    pub slots: RwLock<[Option<Arc<Sample>>; NUM_TRACKS]>,
    /// A file chooser is open for this track.
    pub picking: [AtomicBool; NUM_TRACKS],
    pub loading: [AtomicBool; NUM_TRACKS],
    pub errors: Mutex<[Option<String>; NUM_TRACKS]>,
    /// Every sample ever loaded stays alive here, so the audio thread never
    /// frees memory when it lets go of one.
    graveyard: Mutex<Vec<Arc<Sample>>>,
}

impl SampleSlots {
    /// Decode `path` on a background thread and put it in `track`'s slot.
    /// `on_done` runs on that thread after a successful load.
    pub fn start_load(
        self: &Arc<Self>,
        track: usize,
        path: PathBuf,
        on_done: impl FnOnce(&Sample) + Send + 'static,
    ) {
        let me = self.clone();
        me.loading[track].store(true, Ordering::Relaxed);
        std::thread::spawn(move || me.load_into(track, &path, on_done));
    }

    /// Show the file chooser for `track` and load what the user picks, all on
    /// a background thread. Does nothing if a chooser is already open.
    pub fn pick(self: &Arc<Self>, track: usize, prompt: String, on_done: impl FnOnce(&Sample) + Send + 'static) {
        if self.picking.iter().any(|p| p.load(Ordering::Relaxed)) {
            return;
        }
        let me = self.clone();
        me.picking[track].store(true, Ordering::Relaxed);
        std::thread::spawn(move || {
            let chosen = std::panic::catch_unwind(|| choose_file(&prompt)).unwrap_or_else(|_| Err("File chooser failed".into()));
            me.picking[track].store(false, Ordering::Relaxed);
            match chosen {
                Ok(Some(path)) => {
                    me.loading[track].store(true, Ordering::Relaxed);
                    me.load_into(track, &path, on_done);
                }
                Ok(None) => {}
                Err(e) => me.errors.lock()[track] = Some(e),
            }
        });
    }

    fn load_into(&self, track: usize, path: &Path, on_done: impl FnOnce(&Sample)) {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| load(path)))
            .unwrap_or_else(|_| Err("This file couldn't be read".into()));
        match result {
            Ok(s) => {
                let s = Arc::new(s);
                self.graveyard.lock().push(s.clone());
                on_done(&s);
                self.slots.write()[track] = Some(s);
                self.errors.lock()[track] = None;
            }
            Err(e) => self.errors.lock()[track] = Some(e),
        }
        self.loading[track].store(false, Ordering::Relaxed);
    }

    pub fn clear(&self, track: usize) {
        self.slots.write()[track] = None;
        self.errors.lock()[track] = None;
    }

    pub fn get(&self, track: usize) -> Option<Arc<Sample>> {
        self.slots.read()[track].clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_wav(path: &Path, channels: u16, frames: usize) {
        let rate = 44100u32;
        let mut pcm = Vec::new();
        for i in 0..frames {
            let v = ((i as f32 * 0.05).sin() * 16000.0) as i16;
            for _ in 0..channels {
                pcm.extend_from_slice(&v.to_le_bytes());
            }
        }
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&channels.to_le_bytes());
        w.extend_from_slice(&rate.to_le_bytes());
        w.extend_from_slice(&(rate * channels as u32 * 2).to_le_bytes());
        w.extend_from_slice(&(channels * 2).to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        w.extend_from_slice(&pcm);
        std::fs::write(path, w).unwrap();
    }

    #[test]
    fn loads_stereo_wav_as_mono() {
        let dir = std::env::temp_dir().join("euclid-test-wav");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("hit.wav");
        write_wav(&p, 2, 22050);
        let s = load(&p).unwrap();
        assert_eq!(s.data.len(), 22050);
        assert_eq!(s.rate, 44100.0);
        assert_eq!(s.name, "hit.wav");
        assert_eq!(s.peaks.len(), 64);
        assert!(s.data.iter().any(|x| x.abs() > 0.4));
    }

    #[test]
    fn rejects_non_audio() {
        let dir = std::env::temp_dir().join("euclid-test-wav");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("notes.wav");
        std::fs::write(&p, b"hello, not audio").unwrap();
        assert!(load(&p).is_err());
    }

    #[test]
    fn background_load_fills_slot() {
        let dir = std::env::temp_dir().join("euclid-test-wav");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("bg.wav");
        write_wav(&p, 1, 1000);
        let slots = Arc::new(SampleSlots::default());
        slots.start_load(3, p, |_| {});
        for _ in 0..200 {
            if slots.get(3).is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(slots.get(3).unwrap().data.len(), 1000);
        assert!(!slots.loading[3].load(Ordering::Relaxed));
    }
}
