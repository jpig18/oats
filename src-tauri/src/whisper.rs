//! On-device speech to text with whisper.cpp, and its model downloads.

use anyhow::{bail, Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{io::Write, path::PathBuf, sync::Arc};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

pub struct Model {
    pub id: &'static str,
    pub label: &'static str,
    file: &'static str,
    bytes: u64,
    sha256: &'static str,
}

/// Multilingual models from the whisper.cpp repository, pinned by hash.
pub const MODELS: [Model; 3] = [
    Model {
        id: "base",
        label: "Fast",
        file: "ggml-base.bin",
        bytes: 147_951_465,
        sha256: "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe",
    },
    Model {
        id: "small",
        label: "Balanced",
        file: "ggml-small.bin",
        bytes: 487_601_967,
        sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
    },
    Model {
        id: "large-turbo",
        label: "Most accurate",
        file: "ggml-large-v3-turbo-q5_0.bin",
        bytes: 574_041_195,
        sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
    },
];

#[derive(Serialize)]
pub struct ModelInfo {
    id: &'static str,
    label: &'static str,
    megabytes: u64,
    installed: bool,
}

impl Model {
    pub fn find(id: &str) -> Result<&'static Model> {
        MODELS.iter().find(|m| m.id == id).context("Unknown speech model")
    }

    fn path(&self) -> PathBuf {
        crate::store::data_dir().join("models").join(self.file)
    }

    pub fn installed(&self) -> bool {
        // The hash was checked before the file got this name; the size catches later damage.
        std::fs::metadata(self.path()).is_ok_and(|m| m.len() == self.bytes)
    }

    pub fn info(&self) -> ModelInfo {
        ModelInfo { id: self.id, label: self.label, megabytes: self.bytes / 1_000_000, installed: self.installed() }
    }

    pub async fn download(&self, http: &reqwest::Client, progress: impl Fn(f64)) -> Result<()> {
        let path = self.path();
        let part = path.with_extension("part");
        std::fs::create_dir_all(path.parent().context("no model folder")?)?;
        let url = format!("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/{}", self.file);
        let result = async {
            let mut resp = http.get(url).send().await?.error_for_status()?;
            let mut file = std::fs::File::create(&part)?;
            let mut hash = Sha256::new();
            let (mut done, mut shown) = (0u64, 0u64);
            while let Some(chunk) = resp.chunk().await? {
                file.write_all(&chunk)?;
                hash.update(&chunk);
                done += chunk.len() as u64;
                if done > self.bytes {
                    bail!("the file is larger than expected");
                }
                if (done - shown) * 200 >= self.bytes {
                    shown = done;
                    progress(done as f64 / self.bytes as f64);
                }
            }
            let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
            if digest != self.sha256 {
                bail!("the file doesn't match its published checksum");
            }
            file.sync_all()?;
            std::fs::rename(&part, &path)?;
            Ok(())
        }
        .await;
        if result.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        result.context("Couldn't download the speech model")
    }
}

pub struct Transcriber {
    context: Arc<WhisperContext>,
    language: String,
}

impl Transcriber {
    pub fn load(model: &Model, language: &str) -> Result<Self> {
        if !model.installed() {
            bail!("Download a speech model first.");
        }
        let path = model.path();
        let context = WhisperContext::new_with_params(
            path.to_str().context("model path isn't UTF-8")?,
            WhisperContextParameters::default(),
        )
        .context("Couldn't load the speech model")?;
        Ok(Self { context: Arc::new(context), language: language.into() })
    }

    /// Text of one utterance; empty when it holds no speech.
    pub fn transcribe(&self, samples: &[f32]) -> Result<String> {
        // Whisper is unreliable below about a second, so pad short ones with silence.
        let mut audio = samples.to_vec();
        audio.resize(audio.len().max(crate::audio::RATE * 5 / 4), 0.0);

        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_n_threads(std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).clamp(2, 8)) as i32);
        params.set_language(Some(&self.language));
        params.set_no_context(true);
        // Whisper normally encodes a 30 s window (1500 steps) however short the speech is,
        // which would fall behind a quick back-and-forth. Encode only what's there, plus margin.
        params.set_audio_ctx(((audio.len() * 50).div_ceil(crate::audio::RATE) + 128).clamp(384, 1500) as i32);
        params.set_suppress_blank(true);
        params.set_suppress_nst(true);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);

        let mut state = self.context.create_state()?;
        state.full(params, &audio)?;
        let mut text = String::new();
        for segment in state.as_iter() {
            if segment.no_speech_probability() < 0.6 {
                text.push_str(&segment.to_str_lossy()?);
            }
        }
        Ok(clean(&text))
    }
}

/// Collapse whitespace and drop output that is only a sound tag like "[BLANK_AUDIO]" or "(music)".
fn clean(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut depth = 0i32;
    let spoken = text.chars().any(|c| match c {
        '[' | '(' => {
            depth += 1;
            false
        }
        ']' | ')' => {
            depth -= 1;
            false
        }
        _ => depth <= 0 && c.is_alphanumeric(),
    });
    if spoken { text } else { String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_tags_are_not_speech() {
        assert_eq!(clean(" [BLANK_AUDIO] "), "");
        assert_eq!(clean("(upbeat music) ..."), "");
        assert_eq!(clean("  Hi   there (laughs) "), "Hi there (laughs)");
    }

    /// Needs OATS_TEST_RAW, a 16 kHz mono s16 raw file.
    #[test]
    #[ignore]
    fn speech() {
        let raw = std::fs::read(std::env::var("OATS_TEST_RAW").unwrap()).unwrap();
        let samples: Vec<f32> =
            raw.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
        for model in MODELS.iter().filter(|m| m.installed()) {
            let transcriber = Transcriber::load(model, "en").unwrap();
            for part in [&samples[..], &samples[..samples.len() / 4], &samples[samples.len() / 2..]] {
                let t = std::time::Instant::now();
                let text = transcriber.transcribe(part).unwrap();
                println!("{}: {:.1}s audio in {:.2?}: {text}", model.id, part.len() as f32 / 16000.0, t.elapsed());
                assert!(!text.is_empty());
            }
        }
    }

    /// Downloads the default model for real, into the app's data folder.
    #[tokio::test]
    #[ignore]
    async fn download() {
        let model = Model::find("small").unwrap();
        if !model.installed() {
            model.download(&reqwest::Client::new(), |_| ()).await.unwrap();
        }
        assert!(model.installed());
    }
}
