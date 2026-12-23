//! One recording from start to stop: capture, transcription, and saving as it goes.

use crate::{
    audio::{Capture, Utterance},
    store::{Recording, Segment, Source, State},
    whisper::Transcriber,
};
use anyhow::{Context, Result};
use serde::Serialize;
use std::{
    collections::HashSet,
    sync::{atomic::Ordering, mpsc, Arc, Mutex},
    thread::JoinHandle,
};

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Event {
    Segment { segment: Segment, removed: Vec<u64> },
    Warning { message: String },
}

pub struct Active {
    pub recording: Arc<Mutex<Recording>>,
    capture: Arc<Capture>,
    worker: JoinHandle<()>,
}

impl Active {
    pub fn start(title: String, transcriber: Transcriber, emit: impl Fn(Event) + Clone + Send + Sync + 'static) -> Result<Self> {
        let recording = Recording::new(title);
        recording.save()?;
        let id = recording.id.clone();
        let recording = Arc::new(Mutex::new(recording));
        let (tx, rx) = mpsc::channel();
        let warn = emit.clone();
        let capture = match Capture::start(tx, move |_, message| warn(Event::Warning { message })) {
            Ok(capture) => capture,
            Err(e) => {
                let _ = Recording::delete(&id);
                return Err(e);
            }
        };
        let shared = recording.clone();
        let worker = std::thread::Builder::new()
            .name("transcribe".into())
            .spawn(move || transcribe_all(rx, &transcriber, &shared, &emit))?;
        Ok(Self { recording, capture, worker })
    }

    pub fn levels(&self) -> [f32; 2] {
        [0, 1].map(|i| f32::from_bits(self.capture.levels[i].load(Ordering::Relaxed)))
    }

    /// Stop capturing at once, then wait for the speech already heard to be transcribed.
    pub fn stop(self) -> Result<Recording> {
        self.capture.stop();
        let ended_at = chrono::Local::now().fixed_offset();
        self.worker.join().ok().context("Transcription stopped unexpectedly")?;
        let mut rec = self.recording.lock().unwrap();
        rec.ended_at = Some(ended_at);
        rec.state = State::Pending;
        rec.save()?;
        Ok(rec.clone())
    }
}

fn transcribe_all(rx: mpsc::Receiver<Utterance>, transcriber: &Transcriber, shared: &Mutex<Recording>, emit: &impl Fn(Event)) {
    let mut next_id = 1;
    let mut failed = false;
    for utterance in rx {
        let text = match transcriber.transcribe(&utterance.samples) {
            Ok(text) => text,
            Err(e) => {
                log::error!("transcription: {e:#}");
                if !failed {
                    failed = true;
                    emit(Event::Warning { message: "Some speech couldn't be transcribed.".into() });
                }
                continue;
            }
        };
        if text.is_empty() {
            continue;
        }
        let segment =
            Segment { id: next_id, source: utterance.source, start_ms: utterance.start_ms, end_ms: utterance.end_ms, text };
        next_id += 1;
        let mut rec = shared.lock().unwrap();
        let Some(removed) = insert(&mut rec.segments, segment.clone()) else { continue };
        if let Err(e) = rec.save() {
            log::error!("saving the recording: {e:#}");
            emit(Event::Warning { message: format!("Couldn't save the recording: {e}") });
        }
        drop(rec);
        emit(Event::Segment { segment, removed });
    }
}

/// Add a segment in time order. On speakers the microphone also hears the other
/// side, so a mic segment that repeats overlapping computer audio is dropped,
/// whichever of the two arrives first. None: the new segment was that echo.
fn insert(segments: &mut Vec<Segment>, new: Segment) -> Option<Vec<u64>> {
    let mut removed = Vec::new();
    if new.source == Source::Mic {
        let system: Vec<&Segment> = segments.iter().filter(|s| s.source == Source::System).collect();
        if is_echo(&new, &system) {
            return None;
        }
    } else {
        removed = segments.iter().filter(|s| s.source == Source::Mic && is_echo(s, &[&new])).map(|s| s.id).collect();
        segments.retain(|s| !removed.contains(&s.id));
    }
    let at = segments.partition_point(|s| s.start_ms <= new.start_ms);
    segments.insert(at, new);
    Some(removed)
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).map(String::from).collect()
}

/// Whether most of the mic's words also came out of the speakers at that time.
fn is_echo(mic: &Segment, system: &[&Segment]) -> bool {
    let said = words(&mic.text);
    if said.len() < 4 {
        // Both sides do say "yeah, right" close together. Only the very same words
        // starting at the very same moment are an echo.
        return system.iter().any(|s| s.start_ms.abs_diff(mic.start_ms) < 400 && words(&s.text) == said);
    }
    let heard: HashSet<String> = system
        .iter()
        .filter(|s| s.start_ms < mic.end_ms + 1500 && mic.start_ms < s.end_ms + 1500)
        .flat_map(|s| words(&s.text))
        .collect();
    said.iter().filter(|w| heard.contains(*w)).count() * 4 >= said.len() * 3
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(id: u64, source: Source, start_ms: u64, text: &str) -> Segment {
        Segment { id, source, start_ms, end_ms: start_ms + 2000, text: text.into() }
    }

    #[test]
    fn speaker_echo_is_dropped_in_either_order() {
        let theirs = seg(1, Source::System, 1000, "Let's ship the new release on Friday.");
        let echo = seg(2, Source::Mic, 1200, "let's ship the new release on friday");

        let mut a = vec![];
        insert(&mut a, theirs.clone());
        assert!(insert(&mut a, echo.clone()).is_none());
        assert_eq!(a.len(), 1);

        let mut b = vec![];
        insert(&mut b, echo);
        assert_eq!(insert(&mut b, theirs), Some(vec![2]));
        assert_eq!(b.len(), 1);
    }

    #[test]
    fn real_replies_stay_and_order_is_by_time() {
        let mut s = vec![];
        insert(&mut s, seg(1, Source::System, 5000, "Can we ship the release on Friday?"));
        insert(&mut s, seg(2, Source::Mic, 5500, "Yeah, Friday."));
        insert(&mut s, seg(3, Source::Mic, 60_000, "can we ship the release on friday"));
        insert(&mut s, seg(4, Source::Mic, 100, "Morning everyone, shall we start?"));
        assert_eq!(s.iter().map(|s| s.id).collect::<Vec<_>>(), [4, 1, 2, 3]);
    }

    #[test]
    fn short_echoes_need_the_same_words_at_the_same_moment() {
        let mut s = vec![];
        insert(&mut s, seg(1, Source::System, 3990, "ASK NOT!"));
        assert!(insert(&mut s, seg(2, Source::Mic, 3990, "Ask not.")).is_none());
        assert!(insert(&mut s, seg(3, Source::Mic, 5200, "Ask not.")).is_some());
    }
}
