//! Transcription avec Whisper, compilé dans l'application.
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState, get_lang_id,
    install_logging_hooks,
};

use crate::{
    application::{
        ports::{OnProgress, Transcriber},
        speech::LISTEN_RATE,
    },
    domain::{
        error::{Error, Result},
        transcript::Word,
        voice::Span,
    },
};

pub struct Whisper;

/// Lettres par seconde. Une parole rapide en compte environ vingt-cinq.
const FASTEST_SPEECH: usize = 40;
/// Cinq secondes suffisent pour reconnaître une langue.
const DETECTION: usize = 5 * LISTEN_RATE;

fn failed(e: impl ToString) -> Error {
    Error::Invalid(format!("Transcription impossible : {}", e.to_string()))
}

/// Whisper est compilé avec ces instructions, présentes depuis 2013 environ.
fn supported() -> bool {
    #[cfg(target_arch = "x86_64")]
    return is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") && is_x86_feature_detected!("f16c");
    #[cfg(not(target_arch = "x86_64"))]
    true
}

/// Un cœur sur deux est virtuel et ne fait que ralentir les autres.
fn threads() -> i32 {
    let all = std::thread::available_parallelism().map_or(4, |n| n.get());
    (all / 2).clamp(2, 8) as i32
}

/// Chinois, japonais, coréen : pas d'espace pour séparer les mots.
fn stands_alone(c: char) -> bool {
    ('\u{2E80}'..='\u{9FFF}').contains(&c) || ('\u{AC00}'..='\u{D7AF}').contains(&c)
}

impl Transcriber for Whisper {
    fn transcribe(
        &self,
        model: &Path,
        samples: &[f32],
        passages: &[Span],
        languages: &[String],
        hint: &str,
        cancel: &Arc<AtomicBool>,
        progress: OnProgress,
    ) -> Result<Vec<Word>> {
        if !supported() {
            return Err(Error::Invalid("Le processeur de ce PC est trop ancien pour la transcription".into()));
        }
        install_logging_hooks();
        let mut options = WhisperContextParameters::default();
        options.use_gpu(false);
        let context = WhisperContext::new_with_params(model, options)
            .map_err(|_| Error::Invalid("Le modèle de transcription est illisible".into()))?;
        let mut state = context.create_state().map_err(failed)?;
        let end_of_text = context.token_eot();
        let total: u64 = passages.iter().map(|(a, b)| b - a).sum::<u64>().max(1);
        let at = |ms: u64| (ms as usize * LISTEN_RATE / 1_000).min(samples.len());
        let mut words = Vec::new();
        let mut done = 0;
        for &(from, to) in passages {
            // Whisper refuse un son de moins d'une seconde.
            let mut sound = samples[at(from)..at(to)].to_vec();
            sound.resize(sound.len().max(LISTEN_RATE * 11 / 10), 0.0);
            let language = match languages {
                [one] => Some(one.clone()),
                _ => detect(&mut state, &sound, languages)?,
            };
            let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
            params.set_language(language.as_deref());
            params.set_n_threads(threads());
            params.set_audio_ctx(window(sound.len()));
            params.set_token_timestamps(true);
            params.set_no_context(true);
            params.set_suppress_nst(true);
            params.set_print_progress(false);
            params.set_print_realtime(false);
            params.set_print_special(false);
            params.set_print_timestamps(false);
            if !hint.is_empty() {
                params.set_initial_prompt(&hint.replace('\0', " "));
            }
            // La version « safe » de whisper-rs 0.16 lit une mauvaise adresse et arrête tout.
            // SAFETY: `cancel` vit plus longtemps que l'appel à `full`, seul à utiliser ce pointeur.
            unsafe {
                params.set_abort_callback(Some(cancelled));
                params.set_abort_callback_user_data(Arc::as_ptr(cancel).cast_mut().cast());
            }
            let result = state.full(params, &sound);
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            result.map_err(failed)?;
            collect(&state, end_of_text, from, to, &mut words);
            done += to - from;
            progress(done as f64 / total as f64);
        }
        Ok(words)
    }
}

/// # Safety
/// `flag` doit désigner un `AtomicBool` encore vivant.
unsafe extern "C" fn cancelled(flag: *mut std::ffi::c_void) -> bool {
    unsafe { &*flag.cast::<AtomicBool>() }.load(Ordering::Relaxed)
}

unsafe extern "C" fn skip(
    _: *mut whisper_rs::whisper_rs_sys::whisper_context,
    _: *mut whisper_rs::whisper_rs_sys::whisper_state,
    _: *mut std::ffi::c_void,
) -> bool {
    false
}

/// Whisper analyse toujours trente secondes, même vides. Se limiter à la durée
/// utile le rend deux fois plus rapide. Avec une marge trop courte, il répète
/// la fin : quatre secondes et une fenêtre de 512 suffisent presque toujours.
fn window(samples: usize) -> i32 {
    let steps = samples * 50 / LISTEN_RATE + 200;
    steps.next_multiple_of(64).clamp(512, 1_500) as i32
}

/// Langue la plus probable parmi celles que la personne parle.
fn detect(state: &mut WhisperState, sound: &[f32], languages: &[String]) -> Result<Option<String>> {
    let threads = threads() as usize;
    let start = &sound[..sound.len().min(DETECTION)];
    // `lang_detect` garde la fenêtre du dernier appel à `full` : celui-ci la règle sans rien écouter.
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some("en"));
    params.set_audio_ctx(window(start.len()));
    // SAFETY: `skip` ne lit aucun de ses arguments.
    unsafe { params.set_start_encoder_callback(Some(skip)) };
    state.full(params, start).map_err(failed)?;
    state.pcm_to_mel(start, threads).map_err(failed)?;
    let (_, chances) = state.lang_detect(0, threads).map_err(failed)?;
    let chance = |code: &String| get_lang_id(code).and_then(|id| chances.get(id as usize)).copied().unwrap_or(0.0);
    Ok(languages.iter().max_by(|a, b| chance(a).total_cmp(&chance(b))).cloned())
}

/// Réunit les morceaux de mots : une lettre accentuée peut être coupée en deux.
fn collect(state: &WhisperState, end_of_text: i32, from: u64, to: u64, words: &mut Vec<Word>) {
    let first = words.len();
    let mut spelled: Vec<Vec<u8>> = Vec::new();
    let mut heard = String::new();
    for segment in state.as_iter() {
        // Filet de sécurité : une phrase déjà entendue, redite plus vite que l'on ne peut parler est inventée.
        let text = segment.to_str_lossy().unwrap_or_default().into_owned();
        let inside = |t: i64| t.clamp(0, (to - from) as i64 / 10);
        let spoken = (inside(segment.end_timestamp()) - inside(segment.start_timestamp())).max(0) as usize;
        if heard.contains(text.trim()) && text.chars().count() * 100 > spoken * FASTEST_SPEECH {
            continue;
        }
        heard.push_str(&text);
        let mut starts = true;
        for i in 0..segment.n_tokens() {
            let Some(token) = segment.get_token(i).filter(|t| t.token_id() < end_of_text) else { continue };
            let Ok(bytes) = token.to_bytes() else { continue };
            let head = std::str::from_utf8(bytes).ok().and_then(|t| t.chars().next());
            let data = token.token_data();
            let ms = |centiseconds: i64| (from + centiseconds.max(0) as u64 * 10).min(to);
            if starts || head.is_some_and(|c| c == ' ' || stands_alone(c)) || spelled.is_empty() {
                spelled.push(bytes.to_vec());
                words.push(Word { text: String::new(), start_ms: ms(data.t0), end_ms: ms(data.t1) });
            } else if let (Some(text), Some(word)) = (spelled.last_mut(), words.last_mut()) {
                text.extend_from_slice(bytes);
                word.end_ms = word.end_ms.max(ms(data.t1));
            }
            starts = false;
        }
    }
    for (word, bytes) in words[first..].iter_mut().zip(&spelled) {
        word.text = String::from_utf8_lossy(bytes).into_owned();
    }
    // Entre deux passages, un espace suffit.
    if let Some(word) = words.get_mut(first).filter(|w| !w.text.starts_with(' ')) {
        word.text.insert(0, ' ');
    }
    words.retain(|w| !w.text.trim().is_empty());
}
