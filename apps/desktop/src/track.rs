//! One playing video. FFmpeg decodes it in helper processes, and the picture
//! follows the sound's clock.

use std::{
    io::{self, BufReader, Read},
    path::PathBuf,
    process::{Child, ChildStderr, ChildStdout, Command, Stdio},
    ptr::{self, NonNull},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    thread,
    time::Duration,
};

use ebur128::{EbuR128, Mode};
use objc2_core_foundation::{CFDictionary, CFRetained, CFString, CFType, kCFBooleanTrue};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferCreate, CVPixelBufferGetBaseAddressOfPlane,
    CVPixelBufferGetBytesPerRowOfPlane, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress, kCVPixelBufferIOSurfacePropertiesKey,
    kCVPixelBufferMetalCompatibilityKey, kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
};
use rtrb::{Producer, RingBuffer};

use crate::{
    mixer::{CHANNELS, Controls, MixerHandle, Voice},
    resolve::Source,
};

const FPS: u32 = 30;
const ATTEMPTS: u32 = 4;
const FRAMES_AHEAD: usize = 12;
/// In a combined stream, sound can only be read once the picture before it was,
/// so there has to be room for more of it.
const FRAMES_AHEAD_COMBINED: usize = 60;
const SOUND_AHEAD_SECS: usize = 6;
/// Until this much has been heard, an earlier measurement of the loudness wins.
const TRUST_LOUDNESS_AFTER_SECS: usize = 30;

/// A decoded picture that the GPU can use as it is.
#[derive(Clone)]
pub struct Frame(pub CFRetained<CVPixelBuffer>);

// SAFETY: Core Video buffers may be used from any thread, and a frame is only
// written to before it is sent off.
unsafe impl Send for Frame {}

/// How a track should begin.
pub struct Start {
    pub ffmpeg: PathBuf,
    /// In seconds.
    pub at: f64,
    pub volume: f32,
    pub playing: bool,
    /// From an earlier time it played.
    pub lufs: Option<f32>,
}

pub struct Track {
    pub controls: Arc<Controls>,
    sample_rate: u32,
    start: f64,
    frames: Receiver<(f64, Frame)>,
    next: Option<(f64, Frame)>,
    shown: Option<(f64, Frame)>,
    /// Pictures that were already late when their turn came.
    pub skipped: u64,
    _decoders: Vec<Decoder>,
}

impl Track {
    pub fn new(
        source: &Source,
        start: Start,
        level_loudness: Arc<AtomicBool>,
        mixer: &mut MixerHandle,
    ) -> Self {
        let Start { ffmpeg, at, volume, playing, lufs } = start;
        let controls = Arc::new(Controls::new(volume, playing, level_loudness));
        controls.lufs.set(lufs.unwrap_or(f32::NAN));
        let rate = mixer.sample_rate;
        let at = if source.is_live() { 0.0 } else { at };

        let (write, read) = RingBuffer::new(rate as usize * CHANNELS * SOUND_AHEAD_SECS);
        mixer.add(Voice::new(read, controls.clone()));
        let mut sound = SoundReader { write, rate, known: lufs.is_some(), controls: controls.clone() };
        let sound_output = ["-ac", "2", "-ar", &rate.to_string(), "-f", "f32le"].map(str::to_owned);

        let (width, height) = (source.width & !1, source.height & !1);
        let picture_output = [
            "-vf",
            &format!("fps={FPS},scale={width}:{height}:out_range=full,format=nv12"),
            "-f",
            "rawvideo",
        ]
        .map(str::to_owned);
        let ahead = if source.audio_url.is_some() { FRAMES_AHEAD } else { FRAMES_AHEAD_COMBINED };
        let (send, frames) = sync_channel(ahead);
        let picture = PictureReader { width, height, start: at, send, controls: controls.clone() };

        let args = |parts: &[&[String]]| parts.concat();
        let text = |parts: &[&str]| parts.iter().map(|&part| part.to_owned()).collect::<Vec<_>>();
        let finished = {
            let controls = controls.clone();
            move || {
                controls.sound_ready.store(true, Relaxed);
                controls.decoded.store(true, Relaxed);
            }
        };
        let input = |url: &str| Input { ffmpeg: ffmpeg.clone(), url: url.to_owned(), start: at };
        let decoders = match &source.audio_url {
            Some(audio_url) => vec![
                Decoder::start(
                    input(audio_url),
                    args(&[&text(&["-vn"]), &sound_output, &text(&["pipe:1"])]),
                    move |output, _| sound.read(output),
                    finished,
                ),
                Decoder::start(
                    input(&source.video_url),
                    args(&[&text(&["-an"]), &picture_output, &text(&["pipe:1"])]),
                    move |output, _| picture.read(output),
                    || {},
                ),
            ],
            // One process for both, or they would join a live stream at
            // different moments. FFmpeg is told to be quiet, which leaves its
            // error output free to carry the sound.
            None => vec![Decoder::start(
                input(&source.video_url),
                args(&[
                    &text(&["-map", "0:v:0"]),
                    &picture_output,
                    &text(&["pipe:1", "-map", "0:a:0"]),
                    &sound_output,
                    &text(&["pipe:2"]),
                ]),
                move |pictures, sounds| {
                    thread::scope(|scope| {
                        let sound = scope.spawn(|| sound.read(sounds));
                        picture.read(pictures) && sound.join().unwrap_or(false)
                    })
                },
                finished,
            )],
        };

        Self {
            controls,
            sample_rate: rate,
            start: at,
            frames,
            next: None,
            shown: None,
            skipped: 0,
            _decoders: decoders,
        }
    }

    pub fn position(&self) -> f64 {
        self.start + self.controls.played.load(Relaxed) as f64 / f64::from(self.sample_rate)
    }

    pub fn is_ready(&self) -> bool {
        self.controls.is_ready()
    }

    pub fn has_ended(&self) -> bool {
        self.controls.ended.load(Relaxed)
    }

    /// Moves on to the picture for right now. Call this regularly even when
    /// nobody is looking, or the picture falls behind.
    pub fn advance(&mut self) {
        let now = self.position();
        let mut advanced = 0u64;
        loop {
            if self.next.is_none() {
                self.next = self.frames.try_recv().ok();
            }
            match &self.next {
                Some((time, _)) if *time <= now || self.shown.is_none() => {
                    self.shown = self.next.take();
                    advanced += 1;
                }
                _ => break,
            }
        }
        self.skipped += advanced.saturating_sub(1);
    }

    pub fn frame(&self) -> Option<&Frame> {
        self.shown.as_ref().map(|(_, frame)| frame)
    }

    /// How far the picture is behind the sound, in seconds.
    #[cfg(test)]
    pub fn lag(&self) -> f64 {
        self.shown.as_ref().map_or(0.0, |(time, _)| self.position() - time)
    }
}

impl Drop for Track {
    fn drop(&mut self) {
        self.controls.removed.store(true, Relaxed);
    }
}

struct Input {
    ffmpeg: PathBuf,
    url: String,
    start: f64,
}

impl Input {
    fn command(&self, attempt: u32) -> Command {
        let mut command = Command::new(&self.ffmpeg);
        command.args(["-nostdin", "-hide_banner", "-loglevel", "quiet"]);
        if self.url.starts_with("http") {
            command.args(["-reconnect", "1", "-reconnect_streamed", "1", "-reconnect_delay_max", "5"]);
        }
        command.args(["-hwaccel", "videotoolbox"]);
        if self.start > 0.0 {
            command.args(["-ss", &self.start.to_string()]);
        }
        let url = if attempt % 2 == 1 { backup_server(&self.url) } else { self.url.clone() };
        command.args(["-i", &url]);
        command
    }
}

/// An FFmpeg process and the thread that reads from it. Dropping it ends both.
struct Decoder {
    process: Arc<Mutex<Process>>,
}

#[derive(Default)]
struct Process {
    child: Option<Child>,
    stopped: bool,
}

impl Decoder {
    /// `read` returns whether it got anything. If it didn't, the connection
    /// failed, and the next server is tried.
    fn start(
        input: Input,
        args: Vec<String>,
        mut read: impl FnMut(ChildStdout, ChildStderr) -> bool + Send + 'static,
        finished: impl FnOnce() + Send + 'static,
    ) -> Self {
        let process = Arc::new(Mutex::new(Process::default()));
        let decoder = Self { process: process.clone() };
        thread::spawn(move || {
            for attempt in 0..ATTEMPTS {
                let outputs = {
                    let Ok(mut process) = process.lock() else { return };
                    if process.stopped {
                        return;
                    }
                    let mut command = input.command(attempt);
                    command.args(&args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
                    let mut child = match command.spawn() {
                        Ok(child) => child,
                        Err(error) => {
                            eprintln!("ffmpeg: {error}");
                            break;
                        }
                    };
                    let outputs = child.stdout.take().zip(child.stderr.take());
                    // The one before has ended by itself, but has to be cleaned up.
                    if let Some(mut old) = process.child.replace(child) {
                        let _ = old.wait();
                    }
                    outputs
                };
                if outputs.is_some_and(|(stdout, stderr)| read(stdout, stderr)) {
                    break;
                }
                thread::sleep(Duration::from_millis(300));
            }
            finished();
        });
        decoder
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        if let Ok(mut process) = self.process.lock() {
            process.stopped = true;
            if let Some(child) = &mut process.child {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

/// YouTube's links name a second server (`mn=first,second`) to turn to when the
/// first one, which is in the host name, can't be reached.
fn backup_server(url: &str) -> String {
    let swap = || {
        let host = url.strip_prefix("https://")?.split('/').next()?;
        let param =
            |name: &str| url.split(['?', '&']).find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='));
        let servers = param("mn")?.replace("%2C", ",");
        let backup = servers.split(',').nth(1)?;
        Some(url.replacen(host, &format!("rr{}---{backup}.googlevideo.com", param("fvip")?), 1))
    };
    swap().unwrap_or_else(|| url.to_owned())
}

struct SoundReader {
    write: Producer<f32>,
    rate: u32,
    /// The loudness was measured before.
    known: bool,
    controls: Arc<Controls>,
}

impl SoundReader {
    fn read(&mut self, output: impl Read) -> bool {
        const FRAMES: usize = 1024;
        let Ok(mut meter) = EbuR128::new(CHANNELS as u32, self.rate, Mode::I | Mode::HISTOGRAM) else {
            return true;
        };
        let mut output = BufReader::with_capacity(1 << 16, output);
        let mut bytes = [0u8; FRAMES * CHANNELS * 4];
        let mut samples = [0f32; FRAMES * CHANNELS];
        let mut written = 0;
        while output.read_exact(&mut bytes).is_ok() {
            for (sample, bytes) in samples.iter_mut().zip(bytes.as_chunks::<4>().0) {
                *sample = f32::from_le_bytes(*bytes);
            }
            let _ = meter.add_frames_f32(&samples);
            if written % 10 == 0
                && (!self.known || written * FRAMES > self.rate as usize * TRUST_LOUDNESS_AFTER_SECS)
                && let Ok(lufs) = meter.loudness_global()
                && lufs.is_finite()
            {
                self.controls.lufs.set(lufs as f32);
            }
            while self.write.slots() < samples.len() {
                if self.controls.removed.load(Relaxed) || self.write.is_abandoned() {
                    return true;
                }
                thread::sleep(Duration::from_millis(10));
            }
            for sample in samples {
                let _ = self.write.push(sample);
            }
            written += 1;
            if written * FRAMES >= self.rate as usize {
                self.controls.sound_ready.store(true, Relaxed);
            }
        }
        written > 0
    }
}

struct PictureReader {
    width: usize,
    height: usize,
    start: f64,
    send: SyncSender<(f64, Frame)>,
    controls: Arc<Controls>,
}

impl PictureReader {
    fn read(&self, mut output: impl Read) -> bool {
        let mut index = 0u64;
        while let Ok(frame) = read_frame(&mut output, self.width, self.height) {
            let time = self.start + index as f64 / f64::from(FPS);
            if self.send.send((time, frame)).is_err() {
                return true;
            }
            self.controls.picture_ready.store(true, Relaxed);
            index += 1;
        }
        index > 0
    }
}

/// Reads one NV12 picture straight into memory shared with the GPU.
fn read_frame(output: &mut impl Read, width: usize, height: usize) -> io::Result<Frame> {
    let frame = new_frame(width, height)?;
    let buffer = &*frame.0;
    let flags = CVPixelBufferLockFlags(0);
    // SAFETY: the buffer is locked while its planes are written, every row stays
    // within its plane, and nobody else has the buffer yet.
    unsafe {
        if CVPixelBufferLockBaseAddress(buffer, flags) != 0 {
            return Err(io::Error::other("picture memory is locked"));
        }
        let mut result = Ok(());
        'planes: for (plane, rows) in [(0, height), (1, height / 2)] {
            let base = CVPixelBufferGetBaseAddressOfPlane(buffer, plane).cast::<u8>();
            let stride = CVPixelBufferGetBytesPerRowOfPlane(buffer, plane);
            for row in 0..rows {
                let row = std::slice::from_raw_parts_mut(base.add(row * stride), width);
                result = output.read_exact(row);
                if result.is_err() {
                    break 'planes;
                }
            }
        }
        CVPixelBufferUnlockBaseAddress(buffer, flags);
        result.map(|()| frame)
    }
}

fn new_frame(width: usize, height: usize) -> io::Result<Frame> {
    let failed = || io::Error::other("no memory for a picture");
    // SAFETY: the keys are constants of Core Video, the values have the types it
    // documents, and the created buffer is owned by us.
    unsafe {
        let yes: &CFType = kCFBooleanTrue.ok_or_else(failed)?.as_ref();
        let empty = CFDictionary::<CFString, CFType>::empty();
        let attributes = CFDictionary::<CFString, CFType>::from_slices(
            &[kCVPixelBufferMetalCompatibilityKey, kCVPixelBufferIOSurfacePropertiesKey],
            &[yes, empty.as_ref()],
        );
        let mut buffer: *mut CVPixelBuffer = ptr::null_mut();
        let status = CVPixelBufferCreate(
            None,
            width,
            height,
            kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
            Some(attributes.as_opaque()),
            NonNull::from(&mut buffer),
        );
        match NonNull::new(buffer) {
            Some(buffer) if status == 0 => Ok(Frame(CFRetained::from_raw(buffer))),
            _ => Err(failed()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_backup_server_comes_from_the_link() {
        let url =
            "https://rr1---sn-aaa.googlevideo.com/videoplayback?expire=1&mn=sn-aaa%2Csn-bbb&fvip=5&itag=140";
        let backup =
            "https://rr5---sn-bbb.googlevideo.com/videoplayback?expire=1&mn=sn-aaa%2Csn-bbb&fvip=5&itag=140";
        assert_eq!(backup_server(url), backup);
        let live = "https://manifest.googlevideo.com/api/x.m3u8";
        assert_eq!(backup_server(live), live);
    }
}
