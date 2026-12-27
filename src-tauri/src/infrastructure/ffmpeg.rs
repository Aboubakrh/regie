//! Lecture, aperçus et assemblage des vidéos avec ffmpeg.
use std::{
    fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
};

use serde_json::Value;

use super::subtitles::{self, Subtitles};
use crate::{
    application::ports::{MediaInfo, MediaTools, OnProgress, WAVE_RATE},
    domain::{
        entity::{Category, Fit},
        error::{Error, Result},
        mix::ENVELOPE_RATE,
        montage::{Montage, Source},
        settings::Quality,
        voice::{Span, Treatment},
    },
};

const BACKGROUND: &str = "0x1B1C1E";
const SAMPLE_RATE: usize = 8_000;

pub struct Ffmpeg {
    ffmpeg: Option<PathBuf>,
    ffprobe: Option<PathBuf>,
}

/// Cherche à côté de l'application (Windows), puis dans le PATH.
pub(super) fn locate(name: &str) -> Option<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_owned));
    let path = std::env::var_os("PATH").unwrap_or_default();
    beside.into_iter().chain(std::env::split_paths(&path)).map(|dir| dir.join(&file)).find(|f| f.is_file())
}

pub(super) fn command(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn failed(e: impl ToString) -> Error {
    Error::File(e.to_string())
}

fn seconds(ms: u64) -> String {
    format!("{}.{:03}", ms / 1_000, ms % 1_000)
}

/// Écrit à côté puis renomme : un aperçu visible est toujours complet.
fn atomically(target: &Path, write: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let temporary = target.with_file_name(format!("en-cours-{name}"));
    let result = write(&temporary).and_then(|()| fs::rename(&temporary, target).map_err(failed));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

impl Ffmpeg {
    pub fn detect() -> Self {
        Self { ffmpeg: locate("ffmpeg"), ffprobe: locate("ffprobe") }
    }

    /// Lance ffmpeg et suit sa progression jusqu'à la fin.
    fn run(&self, args: Vec<String>, total_ms: u64, cancel: &AtomicBool, progress: OnProgress) -> Result<()> {
        self.run_in(&std::env::temp_dir(), args, total_ms, cancel, progress)
    }

    /// `folder` contient les fichiers cités par leur seul nom.
    fn run_in(
        &self,
        folder: &Path,
        args: Vec<String>,
        total_ms: u64,
        cancel: &AtomicBool,
        progress: OnProgress,
    ) -> Result<()> {
        let mut child = command(self.ffmpeg.as_deref().ok_or(Error::NoTools)?)
            .current_dir(folder)
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-progress", "pipe:1", "-nostats"])
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(failed)?;
        let mut stderr = child.stderr.take().ok_or_else(|| failed("ffmpeg"))?;
        let errors = thread::spawn(move || {
            let mut text = Vec::new();
            let _ = stderr.read_to_end(&mut text);
            String::from_utf8_lossy(&text).into_owned()
        });
        let stdout = child.stdout.take().ok_or_else(|| failed("ffmpeg"))?;
        for line in BufReader::new(stdout).lines().map_while(std::result::Result::ok) {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                break;
            }
            if let Some(micros) = line.strip_prefix("out_time_us=").and_then(|v| v.parse::<u64>().ok()) {
                progress((micros as f64 / 1_000.0 / total_ms.max(1) as f64).min(1.0));
            }
        }
        let status = child.wait().map_err(failed)?;
        let errors = errors.join().unwrap_or_default();
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        if !status.success() {
            return Err(failed(errors.lines().last().unwrap_or("ffmpeg a échoué")));
        }
        Ok(())
    }

    /// Son en mono, seize bits.
    fn listen(&self, source: &Path, rate: usize) -> Result<Vec<i16>> {
        let output = command(self.ffmpeg.as_deref().ok_or(Error::NoTools)?)
            .args(["-v", "error", "-nostdin", "-i"])
            .arg(source)
            .args(["-map", "0:a:0", "-ac", "1", "-ar", &rate.to_string(), "-f", "s16le", "pipe:1"])
            .output()
            .map_err(failed)?;
        if !output.status.success() {
            return Err(failed("son illisible"));
        }
        Ok(output.stdout.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect())
    }

    fn quick(&self, args: Vec<String>) -> Result<()> {
        self.run(args, 1, &AtomicBool::new(false), &|_| {})
    }
}

macro_rules! args {
    ($($value:expr),* $(,)?) => { vec![$($value.to_string()),*] };
}

impl MediaTools for Ffmpeg {
    fn available(&self) -> bool {
        self.ffmpeg.is_some() && self.ffprobe.is_some()
    }

    fn probe(&self, path: &Path, category: Category) -> Result<MediaInfo> {
        let output = command(self.ffprobe.as_deref().ok_or(Error::NoTools)?)
            .args(["-v", "error", "-show_format", "-show_streams", "-of", "json"])
            .arg(path)
            .output()
            .map_err(failed)?;
        let json: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
        let streams = json["streams"].as_array().map(Vec::as_slice).unwrap_or_default();
        let of = |kind: &str| streams.iter().find(|s| s["codec_type"] == kind);
        let (video, audio) = (of("video"), of("audio"));
        let readable = if category == Category::Audio { audio.is_some() } else { video.is_some() };
        if !output.status.success() || !readable {
            return Err(failed("fichier illisible ou incomplet"));
        }
        let number = |v: &Value| v.as_u64().unwrap_or(0) as u32;
        let (mut width, mut height) =
            video.map(|v| (number(&v["width"]), number(&v["height"]))).unwrap_or_default();
        // Les vidéos de téléphone sont souvent stockées couchées, avec une rotation.
        let rotation = video
            .and_then(|v| v["side_data_list"].as_array())
            .and_then(|l| l.iter().find_map(|d| d["rotation"].as_f64()))
            .unwrap_or(0.0);
        if (rotation.abs() - 90.0).abs() < 1.0 || (rotation.abs() - 270.0).abs() < 1.0 {
            (width, height) = (height, width);
        }
        let duration = json["format"]["duration"].as_str().and_then(|d| d.parse::<f64>().ok()).unwrap_or(0.0);
        Ok(MediaInfo {
            duration_ms: if category == Category::Image { 0 } else { (duration * 1_000.0).round() as u64 },
            width,
            height,
            has_audio: audio.is_some(),
        })
    }

    fn poster(&self, source: &Path, at_ms: u64, target: &Path) -> Result<()> {
        atomically(target, |out| {
            self.quick(args![
                "-ss", seconds(at_ms), "-i", source.display(), "-frames:v", 1, "-vf",
                "scale='min(480,iw)':-2", "-q:v", 4, "-f", "mjpeg", out.display()
            ])
        })
    }

    fn proxy(&self, source: &Path, duration_ms: u64, target: &Path, progress: OnProgress) -> Result<()> {
        atomically(target, |out| {
            let args = args![
                "-i", source.display(), "-map", "0:v:0", "-map", "0:a:0?", "-vf",
                "scale='if(gt(iw,ih),min(960,iw),min(540,iw))':-2,format=yuv420p",
                "-c:v", "libx264", "-preset", "veryfast", "-crf", 26, "-g", 15, "-threads", 4,
                "-c:a", "aac", "-b:a", "128k", "-movflags", "+faststart", "-f", "mp4", out.display()
            ];
            self.run(args, duration_ms, &AtomicBool::new(false), progress)
        })
    }

    fn samples(&self, source: &Path, rate: usize) -> Result<Vec<f32>> {
        Ok(self.listen(source, rate)?.iter().map(|s| f32::from(*s) / 32_768.0).collect())
    }

    fn waveform(&self, source: &Path, target: &Path) -> Result<()> {
        let samples = self.listen(source, SAMPLE_RATE)?;
        let peaks: Vec<u8> = samples
            .chunks(SAMPLE_RATE / WAVE_RATE)
            .map(|c| (c.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0) >> 7).min(255) as u8)
            .collect();
        atomically(target, |out| fs::write(out, peaks).map_err(failed))
    }

    fn render(
        &self,
        montage: &Montage,
        target: &Path,
        live: &Path,
        cancel: &AtomicBool,
        progress: OnProgress,
    ) -> Result<()> {
        let envelopes: Vec<PathBuf> = (0..montage.sounds.len()).map(|n| target.with_extension(format!("volume{n}"))).collect();
        let written = montage.sounds.iter().zip(&envelopes).filter(|(s, _)| !s.envelope.is_empty()).try_for_each(|(s, path)| {
            fs::write(path, s.envelope.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>()).map_err(failed)
        });
        let result = written.and_then(|()| {
            let folder = Subtitles::write(montage, &target.with_extension("sous-titres"))?;
            self.run_in(folder.path(), render_args(montage, target, live, &envelopes), montage.total_ms(), cancel, progress)
        });
        for path in &envelopes {
            let _ = fs::remove_file(path);
        }
        result
    }

    fn treat(&self, source: &Path, treatment: &Treatment, target: &Path) -> Result<()> {
        atomically(target, |out| {
            self.quick(args![
                "-i", source.display(), "-map", "0:a:0", "-af", voice_filters(treatment),
                "-ar", 48_000, "-c:a", "pcm_s16le", "-f", "wav", out.display()
            ])
        })
    }

    fn keep(&self, source: &Path, spans: &[Span], target: &Path) -> Result<()> {
        let labels = |name: &str| (0..spans.len()).map(|i| format!("[{name}{i}]")).collect::<String>();
        let mut graph = format!("[0:a:0]asplit={}{}", spans.len(), labels("a"));
        for (i, (start, end)) in spans.iter().enumerate() {
            graph += &format!(";[a{i}]atrim={}:{},asetpts=PTS-STARTPTS[b{i}]", seconds(*start), seconds(*end));
        }
        graph += &format!(";{}concat=n={}:v=0:a=1[son]", labels("b"), spans.len());
        self.quick(args![
            "-i", source.display(), "-filter_complex", graph, "-map", "[son]", "-c:a", "pcm_s16le", "-f", "wav", target.display()
        ])
    }
}

/// Du plus technique au plus esthétique : nettoyer, équilibrer, puis colorer.
fn voice_filters(t: &Treatment) -> String {
    let part = |amount: u8| f64::from(amount) / 100.0;
    let mut chain = vec!["aresample=48000".to_owned(), "highpass=f=75".into()];
    if t.noise > 0 {
        chain.push(format!("afftdn=nr={:.1}:nf={:.1}:tn=1", 6.0 + 24.0 * part(t.noise), -50.0 + 15.0 * part(t.noise)));
    }
    if t.pitch != 0 {
        let ratio = 2f64.powf(f64::from(t.pitch) / 12.0);
        chain.push(format!("asetrate={:.0},aresample=48000,atempo={:.6}", 48_000.0 * ratio, 1.0 / ratio));
    }
    if t.warmth > 0 {
        chain.push(format!("equalizer=f=170:t=q:w=0.9:g={:.1}", 6.0 * part(t.warmth)));
    }
    if t.clarity > 0 {
        let g = part(t.clarity);
        chain.push(format!("equalizer=f=380:t=q:w=1:g={:.1}", -3.0 * g));
        chain.push(format!("equalizer=f=3800:t=q:w=0.9:g={:.1},treble=f=9000:g={:.1}", 5.0 * g, 3.0 * g));
    }
    if t.compression > 0 {
        let g = part(t.compression);
        chain.push(format!(
            "acompressor=threshold={:.1}dB:ratio={:.2}:attack=6:release=140:knee=4:makeup={:.1}dB",
            -14.0 - 12.0 * g, 1.5 + 3.5 * g, 1.0 + 5.0 * g
        ));
    }
    if t.sibilance > 0 {
        chain.push(format!("deesser=i={:.2}:m=0.5:f=0.5", part(t.sibilance)));
    }
    if t.room > 0 {
        let g = part(t.room) * 0.45;
        chain.push(format!("aecho=0.9:0.9:29|47|83:{:.3}|{:.3}|{:.3}", g, g * 0.7, g * 0.45));
    }
    if t.leveled {
        chain.push("loudnorm=I=-16:TP=-1.5:LRA=8,aresample=48000".into());
    }
    chain.push("alimiter=limit=0.95:level=0".into());
    chain.join(",")
}

fn render_args(montage: &Montage, target: &Path, live: &Path, envelopes: &[PathBuf]) -> Vec<String> {
    let (w, h) = montage.size();
    let fps = montage.fps;
    let total = montage.total_ms();
    let mut inputs: Vec<String> = Vec::new();
    let mut graph: Vec<String> = Vec::new();
    let mut mixed: Vec<String> = Vec::new();
    let mut start = 0;

    for (i, (clip, frames)) in montage.clips.iter().zip(montage.frames()).enumerate() {
        // Une image de marge : la coupe exacte se fait plus bas, à l'image près.
        let length = seconds(clip.duration_ms + 100);
        match &clip.source {
            Source::Video(path) => {
                inputs.extend(args!["-ss", seconds(clip.in_ms), "-t", length, "-i", path.display()]);
            }
            Source::Image(path) => {
                inputs.extend(args!["-loop", 1, "-framerate", fps, "-t", length, "-i", path.display()]);
            }
            Source::Missing => inputs.extend(args![
                "-f", "lavfi", "-t", length, "-i", format!("color=c={BACKGROUND}:s={w}x{h}:r={fps}")
            ]),
        }
        let frame = match clip.fit {
            Fit::Cover => format!("scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}"),
            Fit::Contain => format!(
                "scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color={BACKGROUND}"
            ),
        };
        // Une source trop courte garde sa dernière image jusqu'à la fin du plan.
        graph.push(format!(
            "[{i}:v:0]{frame},setsar=1,fps={fps},format=yuv420p,tpad=stop={frames}:stop_mode=clone,trim=end_frame={frames},setpts=PTS-STARTPTS[v{i}]"
        ));
        if clip.volume > 0.0 && matches!(clip.source, Source::Video(_)) {
            graph.push(sound_filter(i, clip.duration_ms, clip.volume, start, &format!("a{i}")));
            mixed.push(format!("[a{i}]"));
        }
        start += clip.duration_ms;
    }
    let offset = montage.clips.len();
    let mut curves: Vec<&PathBuf> = Vec::new();
    for (n, sound) in montage.sounds.iter().enumerate() {
        inputs.extend(args![
            "-ss", seconds(sound.in_ms), "-t", seconds(sound.duration_ms), "-i", sound.path.display()
        ]);
        if sound.envelope.is_empty() {
            graph.push(sound_filter(offset + n, sound.duration_ms, sound.volume, sound.start_ms, &format!("s{n}")));
        } else {
            let curve = offset + montage.sounds.len() + curves.len();
            curves.push(&envelopes[n]);
            let length = seconds(sound.duration_ms);
            // Une fin exacte : une courbe infinie peut bloquer la multiplication.
            graph.push(format!(
                "[{curve}:a:0]aresample=48000,pan=stereo|c0=c0|c1=c0,apad=pad_dur=0.1,atrim=duration={length},asetpts=PTS-STARTPTS[c{n}]"
            ));
            graph.push(format!(
                "[{}:a:0]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,atrim=duration={length},asetpts=PTS-STARTPTS[b{n}]",
                offset + n
            ));
            graph.push(format!("[b{n}][c{n}]amultiply,adelay={}:all=1[s{n}]", sound.start_ms));
        }
        mixed.push(format!("[s{n}]"));
    }

    for path in curves {
        inputs.extend(args!["-f", "f32le", "-ar", ENVELOPE_RATE, "-ac", 1, "-i", path.display()]);
    }

    let joined: String = (0..offset).map(|i| format!("[v{i}]")).collect();
    let written = if montage.captions.is_empty() { String::new() } else { format!(",{}", subtitles::FILTER) };
    let extra = seconds(total - montage.clips_ms());
    graph.push(format!(
        "{joined}concat=n={offset}:v=1:a=0,tpad=stop_mode=clone:stop_duration={extra}{written},split[film][vue]"
    ));
    graph.push("[vue]fps=2,scale=360:-2[apercu]".into());
    let end = seconds(total);
    if mixed.is_empty() {
        graph.push(format!("anullsrc=r=48000:cl=stereo,atrim=duration={end}[son]"));
    } else {
        // Un silence de longueur exacte : sans fin, ffmpeg ne s'arrête parfois jamais.
        graph.push(format!(
            "{}amix=inputs={}:normalize=0:duration=longest,alimiter=limit=0.95,apad=whole_dur={end},atrim=duration={end}[son]",
            mixed.concat(),
            mixed.len()
        ));
    }

    let (preset, crf) = match montage.quality {
        _ if montage.draft => ("veryfast", 28),
        Quality::Light => ("medium", 26),
        Quality::Standard => ("medium", 22),
        Quality::High => ("medium", 18),
    };
    let mut all = inputs;
    all.extend(args![
        "-filter_complex", graph.join(";"),
        "-map", "[film]", "-map", "[son]",
        "-c:v", "libx264", "-preset", preset, "-crf", crf, "-pix_fmt", "yuv420p", "-r", fps,
        "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", "-f", "mp4", target.display(),
        "-map", "[apercu]", "-c:v", "mjpeg", "-q:v", 5, "-pix_fmt", "yuvj420p",
        "-f", "image2", "-update", 1, "-atomic_writing", 1, live.display(),
    ]);
    all
}

fn sound_filter(input: usize, duration_ms: u64, volume: f64, start_ms: u64, output: &str) -> String {
    format!(
        "[{input}:a:0]aresample=48000,aformat=channel_layouts=stereo,atrim=duration={},asetpts=PTS-STARTPTS,volume={volume:.3},adelay={start_ms}:all=1[{output}]",
        seconds(duration_ms)
    )
}
