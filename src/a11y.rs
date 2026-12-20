#![allow(dead_code)]

#[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
use misaki_rs::{Language, G2P};
#[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
use ndarray::Array;
#[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
use ort::environment::Environment;
#[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
use ort::session::Session;
#[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
use ort::value::TensorRef;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

pub const KOKORO_VOICES: &[(&str, &str)] = &[
    ("af_heart", "Heart (US)"),
    ("af_bella", "Bella (US)"),
    ("am_adam", "Adam (US)"),
    ("bf_emma", "Emma (UK)"),
    ("bm_george", "George (UK)"),
];

const MODEL_FILENAME: &str = "model_quantized.onnx";
const HF_BASE_URL: &str = "https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/main";
const KOKORO_SAMPLE_RATE: u32 = 24_000;
const STYLE_DIM: usize = 256;

/// AccessKit-ready semantic snapshot of the currently visible PDF page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessiblePageSnapshot {
    pub title: String,
    pub page_number: usize,
    pub total_pages: usize,
    pub paragraphs: Vec<String>,
}

impl AccessiblePageSnapshot {
    pub fn from_text(
        title: impl Into<String>,
        page_number: usize,
        total_pages: usize,
        raw_text: &str,
    ) -> Self {
        let paragraphs = raw_text
            .split("\n\n")
            .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|p| !p.is_empty())
            .collect();
        Self {
            title: title.into(),
            page_number,
            total_pages,
            paragraphs,
        }
    }
}

/// Splits text into speakable sentence chunks, only splitting long sentences (>360 chars)
/// at clause boundaries (comma, semicolon, colon, em-dash) or word boundaries as a last resort.
pub fn split_into_sentences(text: &str) -> Vec<String> {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.is_empty() {
        return Vec::new();
    }

    let mut sentences = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = normalized.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        current.push(ch);
        let at_end = i + 1 == chars.len();
        let next_is_space = chars.get(i + 1).is_some_and(|c| c.is_whitespace());
        let is_sentence_end = matches!(ch, '.' | '!' | '?') && (at_end || next_is_space);
        if is_sentence_end && current.len() >= 24 {
            let trimmed = current.trim().to_string();
            if !trimmed.is_empty() {
                sentences.push(trimmed);
            }
            current.clear();
        }
    }
    let tail = current.trim().to_string();
    if !tail.is_empty() {
        sentences.push(tail);
    }

    let mut out = Vec::new();
    for s in sentences {
        if s.len() <= 360 {
            out.push(s);
            continue;
        }
        let mut rest = s.as_str();
        while rest.len() > 360 {
            let limit = rest
                .char_indices()
                .take_while(|(idx, _)| *idx <= 360)
                .last()
                .map(|(idx, _)| idx)
                .unwrap_or(rest.len());
            let window = &rest[..limit];
            let split_at = window
                .rfind(", ")
                .or_else(|| window.rfind("; "))
                .or_else(|| window.rfind(": "))
                .or_else(|| window.rfind("— "))
                .map(|p| p + 1)
                .or_else(|| window.rfind(' '))
                .unwrap_or(limit);
            let piece = rest[..split_at].trim();
            if !piece.is_empty() {
                out.push(piece.to_string());
            }
            rest = rest[split_at..].trim_start();
        }
        if !rest.is_empty() {
            out.push(rest.to_string());
        }
    }
    out
}

/// Trims excessive leading/trailing silence while keeping a natural 50 ms pad.
pub fn trim_silence(samples: &[f32], sample_rate: u32) -> &[f32] {
    const THRESHOLD: f32 = 0.004;
    let pad = (sample_rate as usize) / 20;
    let Some(first) = samples.iter().position(|&s| s.abs() > THRESHOLD) else {
        return samples;
    };
    let last = samples
        .iter()
        .rposition(|&s| s.abs() > THRESHOLD)
        .unwrap_or(first);
    let start = first.saturating_sub(pad);
    let end = (last + 1 + pad).min(samples.len());
    &samples[start..end]
}

/// Maps Kokoro v1.0 IPA phoneme characters to token IDs wrapped with `[0, ..., 0]`.
pub fn kokoro_v10_token_ids(phonemes: &str) -> Vec<i64> {
    let mut ids = Vec::with_capacity(phonemes.len() + 2);
    ids.push(0);
    for ch in phonemes.chars() {
        if ids.len() >= 511 {
            break;
        }
        let id: Option<i64> = match ch {
            ';' => Some(1),
            ':' => Some(2),
            ',' => Some(3),
            '.' => Some(4),
            '!' => Some(5),
            '?' => Some(6),
            '—' => Some(9),
            '…' => Some(10),
            '"' => Some(11),
            '(' => Some(12),
            ')' => Some(13),
            '“' => Some(14),
            '”' => Some(15),
            ' ' => Some(16),
            '\u{0303}' => Some(17),
            'ʣ' => Some(18),
            'ʥ' => Some(19),
            'ʦ' => Some(20),
            'ʨ' => Some(21),
            'ᵝ' => Some(22),
            '\u{AB67}' => Some(23),
            'A' => Some(24),
            'I' => Some(25),
            'O' => Some(31),
            'Q' => Some(33),
            'S' => Some(35),
            'T' => Some(36),
            'W' => Some(39),
            'Y' => Some(41),
            'ᵊ' => Some(42),
            'a' => Some(43),
            'b' => Some(44),
            'c' => Some(45),
            'd' => Some(46),
            'e' => Some(47),
            'f' => Some(48),
            'h' => Some(50),
            'i' => Some(51),
            'j' => Some(52),
            'k' => Some(53),
            'l' => Some(54),
            'm' => Some(55),
            'n' => Some(56),
            'o' => Some(57),
            'p' => Some(58),
            'q' => Some(59),
            'r' => Some(60),
            's' => Some(61),
            't' => Some(62),
            'u' => Some(63),
            'v' => Some(64),
            'w' => Some(65),
            'x' => Some(66),
            'y' => Some(67),
            'z' => Some(68),
            'ɑ' => Some(69),
            'ɐ' => Some(70),
            'ɒ' => Some(71),
            'æ' => Some(72),
            'β' => Some(75),
            'ɔ' => Some(76),
            'ɕ' => Some(77),
            'ç' => Some(78),
            'ɖ' => Some(80),
            'ð' => Some(81),
            'ʤ' => Some(82),
            'ə' => Some(83),
            'ɚ' => Some(85),
            'ɛ' => Some(86),
            'ɜ' => Some(87),
            'ɟ' => Some(90),
            'ɡ' => Some(92),
            'ɥ' => Some(99),
            'ɨ' => Some(101),
            'ɪ' => Some(102),
            'ʝ' => Some(103),
            'ɯ' => Some(110),
            'ɰ' => Some(111),
            'ŋ' => Some(112),
            'ɳ' => Some(113),
            'ɲ' => Some(114),
            'ɴ' => Some(115),
            'ø' => Some(116),
            'ɸ' => Some(118),
            'θ' => Some(119),
            'œ' => Some(120),
            'ɹ' => Some(123),
            'ɾ' => Some(125),
            'ɻ' => Some(126),
            'ʁ' => Some(128),
            'ɽ' => Some(129),
            'ʂ' => Some(130),
            'ʃ' => Some(131),
            'ʈ' => Some(132),
            'ʧ' => Some(133),
            'ʊ' => Some(135),
            'ʋ' => Some(136),
            'ʌ' => Some(138),
            'ɣ' => Some(139),
            'ɤ' => Some(140),
            'χ' => Some(142),
            'ʎ' => Some(143),
            'ʒ' => Some(147),
            'ʔ' => Some(148),
            'ˈ' => Some(156),
            'ˌ' => Some(157),
            'ː' => Some(158),
            'ʰ' => Some(162),
            'ʲ' => Some(164),
            '↓' => Some(169),
            '→' => Some(171),
            '↗' => Some(172),
            '↘' => Some(173),
            'ᵻ' => Some(177),
            _ => None,
        };
        if let Some(tok) = id {
            ids.push(tok);
        }
    }
    ids.push(0);
    ids
}

fn load_voice_style(voice_file: &Path, token_count: usize) -> Result<Vec<f32>, String> {
    let bytes = std::fs::read(voice_file)
        .map_err(|e| format!("Failed to read voice file {}: {e}", voice_file.display()))?;
    let row_bytes = STYLE_DIM * 4;
    let num_rows = bytes.len() / row_bytes;
    if num_rows == 0 {
        return Err(format!("Voice file {} is empty or invalid", voice_file.display()));
    }
    let row_idx = token_count.min(num_rows - 1);
    let start = row_idx * row_bytes;
    let mut style = Vec::with_capacity(STYLE_DIM);
    for chunk in bytes[start..start + row_bytes].chunks_exact(4) {
        style.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    Ok(style)
}

/// Encodes mono `f32` PCM samples (`-1.0..=1.0`) into a 16-bit RIFF/WAV byte buffer.
pub fn encode_wav_pcm16_mono(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let riff_len = 36 + data_len;
    let byte_rate = sample_rate * 2;
    let mut buf = Vec::with_capacity(44 + data_len as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_len.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let pcm = (clamped * i16::MAX as f32).round() as i16;
        buf.extend_from_slice(&pcm.to_le_bytes());
    }
    buf
}

pub fn kokoro_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("rubedopdf")
        .join("kokoro")
}

pub fn model_path() -> PathBuf {
    kokoro_data_dir().join("models").join(MODEL_FILENAME)
}

pub fn voices_dir() -> PathBuf {
    kokoro_data_dir().join("voices")
}

pub fn voice_path(voice: &str) -> PathBuf {
    voices_dir().join(format!("{voice}.bin"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KokoroStatus {
    Ready,
    MissingModel,
    MissingVoice,
}

pub fn kokoro_status(voice: &str) -> KokoroStatus {
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        let _ = voice;
        return KokoroStatus::Ready;
    }
    #[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
    if !model_path().is_file() {
        KokoroStatus::MissingModel
    } else if !voice_path(voice).is_file() {
        KokoroStatus::MissingVoice
    } else {
        KokoroStatus::Ready
    }
}

fn download_file(url: &str, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Failed to create dir: {e}"))?;
    }
    let part = dest.with_extension("part");
    let status = Command::new("curl")
        .args(["-fsSL", url, "-o"])
        .arg(&part)
        .status()
        .map_err(|e| format!("Failed to invoke curl: {e}"))?;
    if !status.success() {
        let _ = std::fs::remove_file(&part);
        return Err(format!("Download failed for {url}"));
    }
    let meta = std::fs::metadata(&part).map_err(|e| format!("Missing downloaded file: {e}"))?;
    if meta.len() == 0 {
        let _ = std::fs::remove_file(&part);
        return Err(format!("Downloaded empty file from {url}"));
    }
    std::fs::rename(&part, dest).map_err(|e| format!("Failed to finalize {}: {e}", dest.display()))
}

pub fn download_kokoro_assets(voice: &str) -> Result<String, String> {
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        let _ = voice;
        return Ok("Using built-in macOS speech on Intel Mac".to_string());
    }
    #[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
    {
        let model = model_path();
        if !model.is_file() {
            let url = format!("{HF_BASE_URL}/onnx/{MODEL_FILENAME}");
            download_file(&url, &model)?;
        }
        let vpath = voice_path(voice);
        if !vpath.is_file() {
            let url = format!("{HF_BASE_URL}/voices/{voice}.bin");
            download_file(&url, &vpath)?;
        }
        Ok(format!("Kokoro-82M voice '{voice}' is ready"))
    }
}

#[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
struct KokoroEngine {
    _env: Environment,
    session: Session,
    g2p_us: G2P,
    g2p_gb: G2P,
}

#[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
impl KokoroEngine {
    fn new(model: &Path) -> Result<Self, String> {
        let env = ort::init()
            .with_name("rubedopdf")
            .build()
            .map_err(|e| format!("Failed to init ONNX Runtime: {e}"))?;
        let session = Session::builder(&env)
            .map_err(|e| format!("Failed to create ORT session builder: {e}"))?
            .commit_from_file(model)
            .map_err(|e| format!("Failed to load Kokoro model {}: {e}", model.display()))?;
        Ok(Self {
            _env: env,
            session,
            g2p_us: G2P::new(Language::EnglishUS),
            g2p_gb: G2P::new(Language::EnglishGB),
        })
    }

    fn synth(&mut self, text: &str, voice: &str, speed: f32) -> Result<Vec<f32>, String> {
        let g2p = if voice.starts_with('b') {
            &self.g2p_gb
        } else {
            &self.g2p_us
        };
        let (phonemes, _) = g2p
            .g2p(text)
            .map_err(|e| format!("G2P error: {e}"))?;
        let ids = kokoro_v10_token_ids(&phonemes);
        let token_count = ids.len().saturating_sub(2);
        let style_vec = load_voice_style(&voice_path(voice), token_count)?;

        let input_ids = Array::from_shape_vec((1, ids.len()), ids)
            .map_err(|e| format!("Shape error: {e}"))?;
        let style = Array::from_shape_vec((1, STYLE_DIM), style_vec)
            .map_err(|e| format!("Style shape error: {e}"))?;
        let speed_arr = Array::from_vec(vec![speed.clamp(0.5, 2.0)]);

        let inputs = ort::inputs![
            "input_ids" => TensorRef::from_array_view(&input_ids).map_err(|e| e.to_string())?,
            "style" => TensorRef::from_array_view(&style).map_err(|e| e.to_string())?,
            "speed" => TensorRef::from_array_view(&speed_arr).map_err(|e| e.to_string())?,
        ];
        let outputs = self
            .session
            .run(inputs)
            .map_err(|e| format!("ORT inference error: {e}"))?;
        let (_, audio) = outputs["waveform"]
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("Output extract error: {e}"))?;
        Ok(audio.to_owned())
    }
}

fn spawn_wav_player(wav_path: &Path) -> Result<Child, String> {
    #[cfg(target_os = "linux")]
    {
        for player in ["pw-play", "paplay", "aplay"] {
            if let Ok(child) = Command::new(player)
                .arg(wav_path)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                return Ok(child);
            }
        }
        Err("No Linux audio player found (checked pw-play, paplay, aplay)".to_string())
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("afplay")
            .arg(wav_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed to launch afplay: {e}"))
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "(New-Object System.Media.SoundPlayer $env:RUBEDOPDF_WAV).PlaySync()",
            ])
            .env("RUBEDOPDF_WAV", wav_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed to launch PowerShell SoundPlayer: {e}"))
    }
}

pub struct SpeechController {
    generation: AtomicU64,
    speaking: AtomicBool,
    active_child: Mutex<Option<Child>>,
    #[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
    cached_engine: Mutex<Option<(PathBuf, KokoroEngine)>>,
}

impl Default for SpeechController {
    fn default() -> Self {
        Self::new()
    }
}

impl SpeechController {
    pub fn new() -> Self {
        Self {
            generation: AtomicU64::new(0),
            speaking: AtomicBool::new(false),
            active_child: Mutex::new(None),
            #[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
            cached_engine: Mutex::new(None),
        }
    }

    pub fn is_speaking(&self) -> bool {
        self.speaking.load(Ordering::Relaxed)
    }

    pub fn stop(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.speaking.store(false, Ordering::SeqCst);
        if let Ok(mut guard) = self.active_child.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    pub fn speak(self: &std::sync::Arc<Self>, text: String, _voice: String, speed: f32) -> Result<(), String> {
        let sentences = split_into_sentences(&text);
        if sentences.is_empty() {
            return Err("No readable text found".to_string());
        }
        self.stop();
        let gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.speaking.store(true, Ordering::SeqCst);
        let controller = std::sync::Arc::clone(self);
        let rate = ((180.0 * speed.clamp(0.5, 2.0)).round() as u32).to_string();
        std::thread::spawn(move || {
            for sentence in sentences {
                if controller.generation.load(Ordering::SeqCst) != gen {
                    break;
                }
                if let Ok(child) = Command::new("say")
                    .args(["-r", &rate, &sentence])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                {
                    if let Ok(mut guard) = controller.active_child.lock() {
                        *guard = Some(child);
                    }
                    loop {
                        if controller.generation.load(Ordering::SeqCst) != gen {
                            if let Ok(mut guard) = controller.active_child.lock() {
                                if let Some(mut c) = guard.take() {
                                    let _ = c.kill();
                                    let _ = c.wait();
                                }
                            }
                            break;
                        }
                        let done = {
                            let mut guard = controller.active_child.lock().ok();
                            match guard.as_deref_mut().and_then(|o| o.as_mut()) {
                                Some(c) => matches!(c.try_wait(), Ok(Some(_)) | Err(_)),
                                None => true,
                            }
                        };
                        if done {
                            if let Ok(mut guard) = controller.active_child.lock() {
                                *guard = None;
                            }
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(25));
                    }
                }
            }
            if controller.generation.load(Ordering::SeqCst) == gen {
                controller.speaking.store(false, Ordering::SeqCst);
            }
        });
        Ok(())
    }

    #[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
    pub fn speak(self: &std::sync::Arc<Self>, text: String, voice: String, speed: f32) -> Result<(), String> {
        match kokoro_status(&voice) {
            KokoroStatus::MissingModel => {
                return Err("Kokoro-82M model not downloaded yet. Open Preferences -> Accessibility to download.".to_string());
            }
            KokoroStatus::MissingVoice => {
                return Err(format!("Kokoro voice '{voice}' not downloaded yet. Open Preferences -> Accessibility to download."));
            }
            KokoroStatus::Ready => {}
        }

        let sentences = split_into_sentences(&text);
        if sentences.is_empty() {
            return Err("No readable text found".to_string());
        }

        self.stop();
        let gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.speaking.store(true, Ordering::SeqCst);
        let controller = std::sync::Arc::clone(self);
        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(2);

        // Producer thread: synthesizes up to 2 chunks ahead while audio plays.
        let prod_controller = std::sync::Arc::clone(&controller);
        std::thread::spawn(move || {
            let model = model_path();
            let mut engine = {
                let mut guard = prod_controller.cached_engine.lock().ok();
                if let Some(ref mut slot) = guard {
                    if let Some((cached_path, cached)) = slot.take() {
                        if cached_path == model {
                            Some(cached)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                }
            };

            if engine.is_none() {
                match KokoroEngine::new(&model) {
                    Ok(loaded) => engine = Some(loaded),
                    Err(e) => {
                        log::warn!("{e}");
                        return;
                    }
                }
            }

            let mut engine = engine.expect("KokoroEngine initialized");
            for sentence in sentences {
                if prod_controller.generation.load(Ordering::SeqCst) != gen {
                    break;
                }
                let samples = match engine.synth(&sentence, &voice, speed) {
                    Ok(audio) => audio,
                    Err(e) => {
                        log::warn!("Kokoro synthesis error: {e}");
                        continue;
                    }
                };
                if prod_controller.generation.load(Ordering::SeqCst) != gen {
                    break;
                }
                let trimmed = trim_silence(&samples, KOKORO_SAMPLE_RATE);
                let wav_bytes = encode_wav_pcm16_mono(trimmed, KOKORO_SAMPLE_RATE);
                if tx.send(wav_bytes).is_err() {
                    break;
                }
            }

            if let Ok(mut guard) = prod_controller.cached_engine.lock() {
                *guard = Some((model, engine));
            }
        });

        // Consumer thread: plays pre-synthesized WAV buffers back-to-back.
        Self::spawn_playback_consumer(controller, gen, rx);

        Ok(())
    }

    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    pub fn speak_document(
        self: &std::sync::Arc<Self>,
        backend: std::sync::Arc<crate::pdf_backend::PdfDocumentBackend>,
        start_page: usize,
        _voice: String,
        speed: f32,
    ) -> Result<(), String> {
        self.stop();
        let gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.speaking.store(true, Ordering::SeqCst);
        let controller = std::sync::Arc::clone(self);
        let rate = ((180.0 * speed.clamp(0.5, 2.0)).round() as u32).to_string();
        std::thread::spawn(move || {
            'pages: for page_idx in start_page..backend.page_count() {
                if controller.generation.load(Ordering::SeqCst) != gen {
                    break 'pages;
                }
                let Some(raw) = backend.extract_text(page_idx) else {
                    continue;
                };
                if raw.trim().is_empty() {
                    continue;
                }
                let clean = crate::pdf_backend::reflow_copied_text(&raw);
                for sentence in split_into_sentences(&clean) {
                    if controller.generation.load(Ordering::SeqCst) != gen {
                        break 'pages;
                    }
                    if let Ok(child) = Command::new("say")
                        .args(["-r", &rate, &sentence])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                    {
                        if let Ok(mut guard) = controller.active_child.lock() {
                            *guard = Some(child);
                        }
                        loop {
                            if controller.generation.load(Ordering::SeqCst) != gen {
                                if let Ok(mut guard) = controller.active_child.lock() {
                                    if let Some(mut c) = guard.take() {
                                        let _ = c.kill();
                                        let _ = c.wait();
                                    }
                                }
                                break 'pages;
                            }
                            let done = {
                                let mut guard = controller.active_child.lock().ok();
                                match guard.as_deref_mut().and_then(|o| o.as_mut()) {
                                    Some(c) => matches!(c.try_wait(), Ok(Some(_)) | Err(_)),
                                    None => true,
                                }
                            };
                            if done {
                                if let Ok(mut guard) = controller.active_child.lock() {
                                    *guard = None;
                                }
                                break;
                            }
                            std::thread::sleep(std::time::Duration::from_millis(25));
                        }
                    }
                }
            }
            if controller.generation.load(Ordering::SeqCst) == gen {
                controller.speaking.store(false, Ordering::SeqCst);
            }
        });
        Ok(())
    }

    #[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
    pub fn speak_document(
        self: &std::sync::Arc<Self>,
        backend: std::sync::Arc<crate::pdf_backend::PdfDocumentBackend>,
        start_page: usize,
        voice: String,
        speed: f32,
    ) -> Result<(), String> {
        match kokoro_status(&voice) {
            KokoroStatus::MissingModel => {
                return Err("Kokoro-82M model not downloaded yet. Open Preferences -> Accessibility to download.".to_string());
            }
            KokoroStatus::MissingVoice => {
                return Err(format!("Kokoro voice '{voice}' not downloaded yet. Open Preferences -> Accessibility to download."));
            }
            KokoroStatus::Ready => {}
        }

        self.stop();
        let gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.speaking.store(true, Ordering::SeqCst);
        let controller = std::sync::Arc::clone(self);
        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(2);

        let prod_controller = std::sync::Arc::clone(&controller);
        std::thread::spawn(move || {
            let model = model_path();
            let mut engine = {
                let mut guard = prod_controller.cached_engine.lock().ok();
                if let Some(ref mut slot) = guard {
                    if let Some((cached_path, cached)) = slot.take() {
                        if cached_path == model { Some(cached) } else { None }
                    } else {
                        None
                    }
                } else {
                    None
                }
            };

            if engine.is_none() {
                match KokoroEngine::new(&model) {
                    Ok(loaded) => engine = Some(loaded),
                    Err(e) => {
                        log::warn!("{e}");
                        return;
                    }
                }
            }

            let mut engine = engine.expect("KokoroEngine initialized");
            'pages: for page_idx in start_page..backend.page_count() {
                if prod_controller.generation.load(Ordering::SeqCst) != gen {
                    break 'pages;
                }
                let Some(raw) = backend.extract_text(page_idx) else {
                    continue;
                };
                if raw.trim().is_empty() {
                    continue;
                }
                let clean = crate::pdf_backend::reflow_copied_text(&raw);
                for sentence in split_into_sentences(&clean) {
                    if prod_controller.generation.load(Ordering::SeqCst) != gen {
                        break 'pages;
                    }
                    let samples = match engine.synth(&sentence, &voice, speed) {
                        Ok(audio) => audio,
                        Err(e) => {
                            log::warn!("Kokoro synthesis error: {e}");
                            continue;
                        }
                    };
                    if prod_controller.generation.load(Ordering::SeqCst) != gen {
                        break 'pages;
                    }
                    let trimmed = trim_silence(&samples, KOKORO_SAMPLE_RATE);
                    let wav_bytes = encode_wav_pcm16_mono(trimmed, KOKORO_SAMPLE_RATE);
                    if tx.send(wav_bytes).is_err() {
                        break 'pages;
                    }
                }
            }

            if let Ok(mut guard) = prod_controller.cached_engine.lock() {
                *guard = Some((model, engine));
            }
        });

        Self::spawn_playback_consumer(controller, gen, rx);
        Ok(())
    }

    fn spawn_playback_consumer(
        controller: std::sync::Arc<Self>,
        gen: u64,
        rx: std::sync::mpsc::Receiver<Vec<u8>>,
    ) {
        std::thread::spawn(move || {
            let temp_wav = std::env::temp_dir().join(format!("rubedopdf_tts_{}_{gen}.wav", std::process::id()));

            for wav_bytes in rx {
                if controller.generation.load(Ordering::SeqCst) != gen {
                    break;
                }
                if std::fs::write(&temp_wav, wav_bytes).is_err() {
                    break;
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&temp_wav, std::fs::Permissions::from_mode(0o600));
                }

                match spawn_wav_player(&temp_wav) {
                    Ok(child) => {
                        if let Ok(mut guard) = controller.active_child.lock() {
                            *guard = Some(child);
                        }
                        loop {
                            if controller.generation.load(Ordering::SeqCst) != gen {
                                if let Ok(mut guard) = controller.active_child.lock() {
                                    if let Some(mut c) = guard.take() {
                                        let _ = c.kill();
                                        let _ = c.wait();
                                    }
                                }
                                break;
                            }
                            let done = {
                                let mut guard = controller.active_child.lock().ok();
                                match guard.as_deref_mut().and_then(|o| o.as_mut()) {
                                    Some(c) => matches!(c.try_wait(), Ok(Some(_)) | Err(_)),
                                    None => true,
                                }
                            };
                            if done {
                                if let Ok(mut guard) = controller.active_child.lock() {
                                    *guard = None;
                                }
                                break;
                            }
                            std::thread::sleep(std::time::Duration::from_millis(25));
                        }
                    }
                    Err(e) => {
                        log::warn!("{e}");
                        break;
                    }
                }
            }

            let _ = std::fs::remove_file(&temp_wav);
            if controller.generation.load(Ordering::SeqCst) == gen {
                controller.speaking.store(false, Ordering::SeqCst);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_into_sentences_handles_punctuation_and_long_runs() {
        let input = "First sentence is short.   Second sentence! And a third? "
            .to_string()
            + &"word ".repeat(90);
        let chunks = split_into_sentences(&input);
        assert!(chunks.len() >= 3);
        assert_eq!(chunks[0], "First sentence is short.");
        assert_eq!(chunks[1], "Second sentence! And a third?");
        assert!(chunks.iter().all(|c| c.len() <= 365));
    }

    #[test]
    fn trim_silence_preserves_50ms_pad() {
        let mut samples = vec![0.0f32; 4800];
        samples.extend(vec![0.5f32; 2400]);
        samples.extend(vec![0.0f32; 4800]);
        let trimmed = trim_silence(&samples, 24_000);
        // 1200 pad + 2400 signal + 1200 pad = 4800 samples
        assert_eq!(trimmed.len(), 4800);
    }

    #[test]
    fn kokoro_v10_token_ids_wraps_with_zero_sentinels() {
        let ids = kokoro_v10_token_ids("həˈloʊ");
        assert_eq!(ids.first().copied(), Some(0));
        assert_eq!(ids.last().copied(), Some(0));
        assert!(ids.len() > 2);
    }

    #[test]
    fn encode_wav_pcm16_mono_writes_valid_riff_header_and_samples() {
        let wav = encode_wav_pcm16_mono(&[0.0, 1.0, -1.0], 24_000);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(wav.len(), 44 + 6);
        assert_eq!(i16::from_le_bytes([wav[44], wav[45]]), 0);
        assert_eq!(i16::from_le_bytes([wav[46], wav[47]]), i16::MAX);
        assert_eq!(i16::from_le_bytes([wav[48], wav[49]]), -i16::MAX);
    }

    #[test]
    fn accessible_page_snapshot_splits_paragraphs() {
        let snap = AccessiblePageSnapshot::from_text(
            "Manual.pdf",
            3,
            10,
            "First   paragraph\nwith line break.\n\nSecond paragraph.\n\n",
        );
        assert_eq!(snap.title, "Manual.pdf");
        assert_eq!(snap.page_number, 3);
        assert_eq!(snap.total_pages, 10);
        assert_eq!(
            snap.paragraphs,
            vec![
                "First paragraph with line break.".to_string(),
                "Second paragraph.".to_string()
            ]
        );
    }
}
