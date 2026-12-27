//! Micro lu par ffmpeg, déjà nécessaire à l'atelier : PulseAudio ou PipeWire
//! sous Linux, DirectShow sous Windows.
use std::{
    io::Read,
    process::Stdio,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use super::ffmpeg::{command, locate};
use crate::{
    application::ports::{Input, MIC_RATE, Microphone, OnSamples},
    domain::error::{Error, Result},
};

pub struct FfmpegMicrophone;

/// Un vingtième de seconde.
const CHUNK: usize = MIC_RATE as usize / 20 * 2;

fn failed(e: impl ToString) -> Error {
    Error::File(e.to_string())
}

pub(super) fn device_args(input: &str) -> Vec<String> {
    let args: [&str; 4] = if cfg!(windows) {
        ["-f", "dshow", "-audio_buffer_size", "50"]
    } else {
        ["-f", "pulse", "-fragment_size", "9600"]
    };
    let name = if cfg!(windows) { format!("audio={input}") } else { input.to_owned() };
    args.into_iter().map(str::to_owned).chain(["-i".to_owned(), name]).collect()
}

/// `* nom [Description] (audio)`. Les « monitor » réécoutent les haut-parleurs.
fn parse_pulse(text: &str) -> Vec<Input> {
    let mut inputs: Vec<(bool, Input)> = text
        .lines()
        .filter_map(|line| {
            let default = line.trim_start().starts_with("* ");
            let (id, rest) = line.trim_start().trim_start_matches("* ").split_once(" [")?;
            let name = rest.rsplit_once(']')?.0;
            (!id.ends_with(".monitor") && !id.contains(' ')).then(|| (default, Input { id: id.into(), name: name.into() }))
        })
        .collect();
    inputs.sort_by_key(|(default, _)| !default);
    inputs.into_iter().map(|(_, input)| input).collect()
}

/// `"Microphone (Realtek)" (audio)`, suivi de son nom interne, sans ambiguïté.
fn parse_dshow(text: &str) -> Vec<Input> {
    let quoted = |line: &str| Some(line.split_once('"')?.1.rsplit_once('"')?.0.to_owned());
    let mut inputs: Vec<Input> = Vec::new();
    let mut audio = false;
    for line in text.lines() {
        if line.contains("Alternative name") {
            if let (true, Some(input), Some(id)) = (audio, inputs.last_mut(), quoted(line)) {
                input.id = id;
            }
        } else if let Some(name) = quoted(line) {
            audio = line.trim_end().ends_with("(audio)");
            if audio {
                inputs.push(Input { id: name.clone(), name });
            }
        }
    }
    inputs
}

impl Microphone for FfmpegMicrophone {
    fn inputs(&self) -> Result<Vec<Input>> {
        let mut list = command(&locate("ffmpeg").ok_or(Error::NoTools)?);
        list.args(["-hide_banner", "-nostdin"]);
        if cfg!(windows) {
            list.args(["-list_devices", "true", "-f", "dshow", "-i", "dummy"]);
        } else {
            list.args(["-sources", "pulse"]);
        }
        let output = list.output().map_err(failed)?;
        let text = [output.stdout, output.stderr].map(|b| String::from_utf8_lossy(&b).into_owned()).concat();
        Ok(if cfg!(windows) { parse_dshow(&text) } else { parse_pulse(&text) })
    }

    fn listen(&self, input: &str, stop: &Arc<AtomicBool>, heard: OnSamples) -> Result<()> {
        let mut child = command(&locate("ffmpeg").ok_or(Error::NoTools)?)
            .args(["-hide_banner", "-loglevel", "error", "-nostdin"])
            .args(device_args(input))
            .args(["-ac", "1", "-ar", &MIC_RATE.to_string(), "-f", "s16le", "-flush_packets", "1", "pipe:1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(failed)?;
        let (Some(mut sound), Some(mut errors)) = (child.stdout.take(), child.stderr.take()) else {
            return Err(failed("micro"));
        };
        // Un micro débranché peut se taire sans prévenir : la fermeture ne l'attend pas.
        let child = Arc::new(Mutex::new(child));
        let ended = Arc::new(AtomicBool::new(false));
        let guard = {
            let (child, stop, ended) = (child.clone(), stop.clone(), ended.clone());
            thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) && !ended.load(Ordering::Relaxed) {
                    thread::sleep(Duration::from_millis(30));
                }
                let mut child = child.lock().unwrap_or_else(|e| e.into_inner());
                let _ = child.kill();
                let _ = child.wait();
            })
        };
        let mut buffer = vec![0; CHUNK];
        let mut result = Ok(());
        while !stop.load(Ordering::Relaxed) && result.is_ok() && sound.read_exact(&mut buffer).is_ok() {
            let samples: Vec<i16> = buffer.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
            result = heard(&samples);
        }
        ended.store(true, Ordering::Relaxed);
        let _ = guard.join();
        result?;
        let mut text = String::new();
        let _ = errors.read_to_string(&mut text);
        match text.lines().last() {
            Some(_) if !stop.load(Ordering::Relaxed) => {
                Err(failed("micro indisponible. Vérifie qu’il est branché et autorisé dans les réglages du système"))
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liste_les_micros_de_linux() {
        let text = "Auto-detected sources for pulse:\n  alsa_output.pci.monitor [Monitor of Audio interne] (none)\n  usb_mic [Rode NT-USB [2]] (audio)\n* alsa_input.pci [Audio interne] (none)\n";
        let inputs = parse_pulse(text);
        assert_eq!(inputs.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Audio interne", "Rode NT-USB [2]"]);
        assert_eq!(inputs[0].id, "alsa_input.pci");
    }

    #[test]
    fn liste_les_micros_de_windows() {
        let text = "[dshow @ 01] \"HD Webcam\" (video)\n[dshow @ 01]   Alternative name \"@device_pnp_x\"\n[dshow @ 01] \"Réseau de microphones (Realtek)\" (audio)\n[dshow @ 01]   Alternative name \"@device_cm_{33D9}\\wave_{A1}\"\ndummy: Immediate exit requested\n";
        let inputs = parse_dshow(text);
        assert_eq!(inputs.len(), 1);
        assert_eq!(inputs[0].name, "Réseau de microphones (Realtek)");
        assert_eq!(inputs[0].id, "@device_cm_{33D9}\\wave_{A1}");
    }
}
