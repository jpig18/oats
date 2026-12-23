//! Audio capture through PipeWire's own `pw-record`, and splitting the stream
//! into utterances at pauses.

use crate::store::Source;
use anyhow::{Context, Result};
use std::{
    collections::VecDeque,
    io::Read,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::Sender,
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

pub const RATE: usize = 16_000;
const FRAME: usize = RATE * 30 / 1000;

pub struct Utterance {
    pub source: Source,
    pub start_ms: u64,
    pub end_ms: u64,
    pub samples: Vec<f32>,
}

fn ms(samples: u64) -> u64 {
    samples * 1000 / RATE as u64
}

fn spawn(source: Source) -> Result<Child> {
    let mut cmd = Command::new("pw-record");
    cmd.args(["--rate", "16000", "--channels", "1", "--format", "s16", "--media-role", "Communication"]);
    if raw_flag_needed() {
        cmd.arg("--raw");
    }
    if source == Source::System {
        // Record what the default output plays instead of a microphone.
        cmd.args(["-P", "{ stream.capture.sink=true }"]);
    }
    cmd.arg("-")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("Couldn't start pw-record. Oats needs PipeWire (package pipewire-bin or pipewire-utils).")
}

/// Newer PipeWire writes a file header to stdout unless told not to.
fn raw_flag_needed() -> bool {
    Command::new("pw-record")
        .arg("--help")
        .output()
        .map(|o| [o.stdout, o.stderr].iter().any(|t| String::from_utf8_lossy(t).contains("--raw")))
        .unwrap_or(false)
}

/// Shared between the capture threads and whoever stops them.
pub struct Capture {
    stop: AtomicBool,
    children: Mutex<Vec<Child>>,
    /// Loudness of each source, as f32 bits, for the level meters.
    pub levels: [AtomicU32; 2],
}

impl Capture {
    /// Start both sources. The channel closes once capture has fully stopped.
    pub fn start(out: Sender<Utterance>, on_error: impl Fn(Source, String) + Send + Sync + 'static) -> Result<Arc<Self>> {
        let capture = Arc::new(Self { stop: AtomicBool::new(false), children: Mutex::default(), levels: Default::default() });
        let on_error = Arc::new(on_error);
        let origin = Instant::now();
        for source in [Source::Mic, Source::System] {
            // Start the first process here so a missing PipeWire is reported at once.
            let stdout = match capture.launch(source) {
                Ok(stdout) => stdout,
                Err(e) => {
                    capture.stop();
                    return Err(e);
                }
            };
            let (capture, out, on_error) = (capture.clone(), out.clone(), on_error.clone());
            std::thread::Builder::new().name(format!("capture-{source:?}")).spawn(move || {
                capture.run(source, stdout, origin, &out, &*on_error);
            })?;
        }
        Ok(capture)
    }

    fn launch(&self, source: Source) -> Result<std::process::ChildStdout> {
        let mut child = spawn(source)?;
        let stdout = child.stdout.take().context("pw-record has no output")?;
        self.children.lock().unwrap().push(child);
        // stop() may have run between the caller's check and the push.
        if self.stop.load(Ordering::SeqCst) {
            self.kill_children();
        }
        Ok(stdout)
    }

    fn run(
        &self,
        source: Source,
        first: std::process::ChildStdout,
        origin: Instant,
        out: &Sender<Utterance>,
        on_error: &(dyn Fn(Source, String) + Send + Sync),
    ) {
        let mut segmenter = Segmenter::default();
        let mut stdout = Some(first);
        let mut reported = false;
        while !self.stop.load(Ordering::SeqCst) {
            let Some(mut pipe) = stdout.take() else {
                std::thread::sleep(Duration::from_secs(1));
                if self.stop.load(Ordering::SeqCst) {
                    break;
                }
                match self.launch(source) {
                    Ok(pipe) => stdout = Some(pipe),
                    Err(e) => log::warn!("restarting capture: {e:#}"),
                }
                continue;
            };
            let mut bytes = vec![0u8; FRAME * 2];
            while pipe.read_exact(&mut bytes).is_ok() {
                let frame: Vec<f32> =
                    bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
                self.levels[source as usize].store(rms(&frame).to_bits(), Ordering::Relaxed);
                let now = (origin.elapsed().as_secs_f64() * RATE as f64) as u64;
                for (start, samples) in segmenter.push(&frame, now) {
                    let _ = out.send(utterance(source, start, samples));
                }
            }
            if !self.stop.load(Ordering::SeqCst) && !reported {
                reported = true;
                let name = if source == Source::Mic { "microphone" } else { "computer audio" };
                on_error(source, format!("The {name} stream was interrupted. Reconnecting."));
            }
        }
        if let Some((start, samples)) = segmenter.flush() {
            let _ = out.send(utterance(source, start, samples));
        }
    }

    fn kill_children(&self) {
        for mut child in self.children.lock().unwrap().drain(..) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.kill_children();
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop();
    }
}

fn utterance(source: Source, start: u64, samples: Vec<f32>) -> Utterance {
    Utterance { source, start_ms: ms(start), end_ms: ms(start + samples.len() as u64), samples }
}

fn rms(frame: &[f32]) -> f32 {
    (frame.iter().map(|s| s * s).sum::<f32>() / frame.len().max(1) as f32).sqrt()
}

const PREROLL_FRAMES: usize = 10; // 300 ms
const HANGOVER_FRAMES: usize = 23; // about 700 ms of quiet ends an utterance
const MIN_SPEECH_FRAMES: usize = 7; // shorter than about 200 ms is a click, not a word
const MAX_FRAMES: usize = 666; // about 20 s, safely inside Whisper's 30 s window
const MIN_THRESHOLD: f32 = 0.004;
/// However noisy the room, anything this loud counts as speech. Without a cap, a
/// long unbroken turn would raise the floor until the speaker was gated out.
const MAX_THRESHOLD: f32 = 0.02;
/// If the stream falls this far behind the clock (a suspend, a restart), re-anchor it.
const MAX_LAG: u64 = RATE as u64 * 3 / 2;

/// An energy gate with an adaptive noise floor. Positions are samples since the
/// recording started.
struct Segmenter {
    position: u64,
    floor: f32,
    preroll: VecDeque<Vec<f32>>,
    current: Vec<f32>,
    start: u64,
    speech: usize,
    quiet: usize,
}

impl Default for Segmenter {
    fn default() -> Self {
        Self { position: 0, floor: 0.002, preroll: VecDeque::new(), current: Vec::new(), start: 0, speech: 0, quiet: 0 }
    }
}

impl Segmenter {
    fn push(&mut self, frame: &[f32], now: u64) -> Vec<(u64, Vec<f32>)> {
        let mut done = Vec::new();
        if now > self.position + frame.len() as u64 + MAX_LAG {
            done.extend(self.flush());
            self.preroll.clear();
            self.position = now - frame.len() as u64;
        }
        let level = rms(frame);
        let loud = level > (self.floor * 3.0).clamp(MIN_THRESHOLD, MAX_THRESHOLD);
        // Fall to a quieter room quickly, rise slowly so speech doesn't become the floor.
        let rate = if level < self.floor { 0.2 } else { 0.002 };
        self.floor += (level - self.floor) * rate;

        if self.current.is_empty() {
            if loud {
                self.start = self.position - self.preroll.iter().map(|f| f.len() as u64).sum::<u64>();
                self.current.extend(self.preroll.drain(..).flatten());
                self.current.extend_from_slice(frame);
                (self.speech, self.quiet) = (1, 0);
            } else {
                if self.preroll.len() == PREROLL_FRAMES {
                    self.preroll.pop_front();
                }
                self.preroll.push_back(frame.to_vec());
            }
        } else {
            self.current.extend_from_slice(frame);
            if loud {
                self.speech += 1;
                self.quiet = 0;
            } else {
                self.quiet += 1;
            }
            let frames = self.current.len() / FRAME;
            // In a long turn, take a shorter pause as the cut rather than splitting a word.
            let enough_quiet = if frames > MAX_FRAMES / 2 { HANGOVER_FRAMES / 3 } else { HANGOVER_FRAMES };
            if self.quiet >= enough_quiet || frames >= MAX_FRAMES {
                self.position += frame.len() as u64;
                done.extend(self.flush());
                return done;
            }
        }
        self.position += frame.len() as u64;
        done
    }

    fn flush(&mut self) -> Option<(u64, Vec<f32>)> {
        let samples = std::mem::take(&mut self.current);
        let speech = std::mem::take(&mut self.speech);
        self.quiet = 0;
        (speech >= MIN_SPEECH_FRAMES).then_some((self.start, samples))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(seg: &mut Segmenter, amplitude: f32, millis: usize, out: &mut Vec<(u64, Vec<f32>)>) {
        for _ in 0..millis / 30 {
            let frame: Vec<f32> = (0..FRAME).map(|i| amplitude * (i as f32 * 0.3).sin()).collect();
            let now = seg.position + FRAME as u64;
            out.extend(seg.push(&frame, now));
        }
    }

    #[test]
    fn splits_at_pauses_and_keeps_times() {
        let (mut seg, mut out) = (Segmenter::default(), Vec::new());
        feed(&mut seg, 0.0005, 3000, &mut out);
        feed(&mut seg, 0.2, 1500, &mut out);
        feed(&mut seg, 0.0005, 1500, &mut out);
        feed(&mut seg, 0.2, 1500, &mut out);
        out.extend(seg.flush());
        assert_eq!(out.len(), 2);
        assert!((2600..=2800).contains(&ms(out[0].0)), "{}", ms(out[0].0));
        assert!((5600..=5800).contains(&ms(out[1].0)), "{}", ms(out[1].0));
    }

    #[test]
    fn ignores_silence_and_clicks() {
        let (mut seg, mut out) = (Segmenter::default(), Vec::new());
        feed(&mut seg, 0.0, 5000, &mut out);
        feed(&mut seg, 0.3, 60, &mut out);
        feed(&mut seg, 0.0, 5000, &mut out);
        assert!(out.is_empty() && seg.flush().is_none());
    }

    #[test]
    fn long_speech_is_cut_without_losing_samples() {
        let (mut seg, mut out) = (Segmenter::default(), Vec::new());
        feed(&mut seg, 0.3, 45_000, &mut out);
        out.extend(seg.flush());
        assert!(out.iter().all(|(_, s)| s.len() <= MAX_FRAMES * FRAME));
        assert_eq!(out.iter().map(|(_, s)| s.len()).sum::<usize>(), 45_000 / 30 * FRAME);
    }

    #[test]
    fn a_stalled_stream_catches_up_with_the_clock() {
        let mut seg = Segmenter::default();
        let frame = vec![0.0; FRAME];
        seg.push(&frame, FRAME as u64);
        seg.push(&frame, 60 * RATE as u64);
        assert_eq!(seg.position, 60 * RATE as u64);
    }
}
