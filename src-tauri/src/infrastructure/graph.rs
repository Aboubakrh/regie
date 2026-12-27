//! Traduit un montage en arguments pour ffmpeg.
use std::path::{Path, PathBuf};

use super::{ffmpeg::seconds, subtitles};
use crate::domain::{
    entity::{Aspect, CaptionStyle, Fit},
    export::Codec,
    mix::ENVELOPE_RATE,
    montage::{Look, Montage, Source, Template},
    settings::Quality,
    transition::Blend,
};

const BACKGROUND: &str = "0x1B1C1E";
/// Étapes d'un modèle dans l'atelier. `TemplateLayer` lit la même grille.
const STEPS: u64 = 24;

macro_rules! args {
    ($($value:expr),* $(,)?) => { vec![$($value.to_string()),*] };
}
pub(super) use args;

/// Un modèle de transition ouvert par ffmpeg. `decoder` lit la transparence des WebM.
pub fn template_input(template: &Template, decoder: Option<&str>) -> Vec<String> {
    let mut input = Vec::new();
    if let Some(decoder) = decoder {
        input.extend(args!["-c:v", decoder]);
    }
    input.extend(args!["-i", template.path.display()]);
    input
}

/// Étire un modèle sur `frames` images et le prépare : masque gris, ou image à poser.
fn template_filter(template: &Template, w: u32, h: u32, fps: u64, frames: u64) -> String {
    let still = template.duration_ms == 0;
    let mask = matches!(template.blend, Blend::Mask | Blend::Reverse);
    let speed = if still { 1.0 } else { frames as f64 * 1_000.0 / (fps * template.duration_ms) as f64 };
    // La dernière image reste affichée si le fichier finit trop tôt.
    let timing = if still {
        format!("loop=loop={frames}:size=1,settb=1/{fps},setpts=N,trim=end_frame={frames},fps={fps}")
    } else {
        format!(
            "setpts=(PTS-STARTPTS)*{speed:.6},fps={fps},tpad=stop={frames}:stop_mode=clone,trim=end_frame={frames},setpts=PTS-STARTPTS,fps={fps}"
        )
    };
    let size = if mask {
        format!("scale={w}:{h}")
    } else {
        format!("scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}")
    };
    let look = match template.blend {
        Blend::Mask | Blend::Reverse => {
            // Passer par le RVB donne un gris complet, de 0 à 255.
            let mut gray = "format=gbrp,extractplanes=g".to_owned();
            if template.blend == Blend::Reverse {
                gray += ",negate";
            }
            if still {
                // Un dégradé fixe : les zones noires laissent passer le nouveau plan en premier.
                gray += &format!(",geq=lum='clip((1.15*255*(N+0.5)/{frames}-lum(X,Y))/0.15,0,255)'");
            }
            gray
        }
        Blend::Alpha => "format=rgba".into(),
        Blend::Black => "format=gbrp".into(),
        Blend::Green => "chromakey=0x00D030:0.15:0.06,despill=type=green,format=rgba".into(),
    };
    format!("{timing},{size},setsar=1,{look}")
}

/// Les étapes d'un modèle, rangées dans une grille de six colonnes.
pub fn strip_args(template: &Template, decoder: Option<&str>, aspect: Aspect, target: &Path) -> Vec<String> {
    let (w, h) = match aspect {
        Aspect::Portrait => (216, 384),
        Aspect::Square => (270, 270),
        Aspect::Landscape => (384, 216),
    };
    let ready = template_filter(template, w, h, STEPS, STEPS);
    let graph = if matches!(template.blend, Blend::Mask | Blend::Reverse) {
        format!("[0:v:0]{ready}[m];color=c=white:s={w}x{h}:r={STEPS}:d=1,format=rgba[p];[p][m]alphamerge,tile=6x4[o]")
    } else {
        format!("[0:v:0]{ready},format=rgba,tile=6x4[o]")
    };
    let mut all = template_input(template, decoder);
    all.extend(args![
        "-filter_complex",
        graph,
        "-map",
        "[o]",
        "-frames:v",
        1,
        "-c:v",
        "png",
        "-f",
        "image2",
        target.display()
    ]);
    all
}

/// Une transition entre deux morceaux de `frames` images, `a` puis `b`.
fn crossing(look: &Look, a: &str, b: &str, model: usize, n: usize, size: (u32, u32), fps: u64, frames: u64) -> String {
    let (w, h) = size;
    let exact = format!(
        "format=yuv420p,setsar=1,tpad=stop=2:stop_mode=clone,trim=end_frame={frames},setpts=PTS-STARTPTS,fps={fps}[x{n}]"
    );
    let template = match look {
        Look::Native(kind) => {
            let name = kind.filter().unwrap_or("fade");
            let duration = frames as f64 / fps as f64;
            return format!("{a}{b}xfade=transition={name}:duration={duration:.6}:offset=0,{exact}");
        }
        Look::Template(template) => template,
    };
    let ready = format!("[{model}:v:0]{}[m{n}]", template_filter(template, w, h, fps, frames));
    if matches!(template.blend, Blend::Mask | Blend::Reverse) {
        return format!(
            "{ready};{b}format=yuva420p[b{n}k];[b{n}k][m{n}]alphamerge[k{n}];{a}[k{n}]overlay=format=auto,{exact}"
        );
    }
    // Posé sur la coupe, qui tombe au milieu du modèle.
    let half = frames / 2;
    let base = if half == 0 {
        format!("{a}nullsink;{b}null[j{n}]")
    } else {
        format!(
            "{a}trim=end_frame={half},setpts=PTS-STARTPTS[p{n}];{b}trim=start_frame={half},setpts=PTS-STARTPTS[q{n}];\
             [p{n}][q{n}]concat=n=2:v=1:a=0,fps={fps}[j{n}]"
        )
    };
    let laid = if template.blend == Blend::Black {
        format!("[j{n}]format=gbrp[g{n}];[g{n}][m{n}]blend=all_mode=screen,{exact}")
    } else {
        format!("[j{n}][m{n}]overlay=format=auto,{exact}")
    };
    format!("{ready};{base};{laid}")
}

/// `decoders` suit l'ordre des modèles du montage.
pub fn render_args(
    montage: &Montage,
    target: &Path,
    live: &Path,
    envelopes: &[PathBuf],
    decoders: &[Option<String>],
) -> Vec<String> {
    let (w, h) = montage.size();
    let fps = montage.fps();
    let total = montage.total_ms();
    let end = seconds(total);
    let with_picture = !montage.export.audio_only;
    let mut inputs: Vec<String> = Vec::new();
    let mut graph: Vec<String> = Vec::new();
    let mut mixed: Vec<String> = Vec::new();
    let clips = montage.clips.len();
    let (frames, crossings) = (montage.frames(), montage.crossings());
    let curves = montage.sounds.iter().filter(|s| !s.envelope.is_empty()).count();
    let mut models: Vec<&Template> = Vec::new();
    let mut film: Vec<String> = Vec::new();
    let mut start = 0;

    for (i, clip) in montage.clips.iter().enumerate() {
        // Le plan continue pendant la transition du suivant.
        let tail = crossings.get(i + 1).copied().unwrap_or(0);
        // Une image de marge : la coupe exacte se fait plus bas, à l'image près.
        let length = seconds(clip.duration_ms + tail * 1_000 / fps + 100);
        match &clip.source {
            Source::Video(path) => {
                inputs.extend(args!["-ss", seconds(clip.in_ms), "-t", length, "-i", path.display()]);
            }
            Source::Image(path) => {
                inputs.extend(args!["-loop", 1, "-framerate", fps, "-t", length, "-i", path.display()]);
            }
            Source::Missing => inputs.extend(args![
                "-f",
                "lavfi",
                "-t",
                length,
                "-i",
                format!("color=c={BACKGROUND}:s={w}x{h}:r={fps}")
            ]),
        }
        if clip.volume > 0.0 && matches!(clip.source, Source::Video(_)) {
            graph.push(sound_filter(i, clip.duration_ms, clip.volume, start, &format!("a{i}")));
            mixed.push(format!("[a{i}]"));
        }
        start += clip.duration_ms;
        if !with_picture {
            continue;
        }

        let frame = match clip.fit {
            Fit::Cover => {
                format!("scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}")
            }
            Fit::Contain => format!(
                "scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color={BACKGROUND}"
            ),
        };
        // Une source trop courte garde sa dernière image jusqu'à la fin du plan.
        let count = frames[i] + tail;
        graph.push(format!(
            "[{i}:v:0]{frame},setsar=1,fps={fps},format=yuv420p,tpad=stop={count}:stop_mode=clone,trim=end_frame={count},setpts=PTS-STARTPTS,fps={fps}[v{i}]"
        ));
        let head = crossings[i];
        let parts: Vec<(&str, u64, u64)> = [("h", 0, head), ("c", head, frames[i]), ("t", frames[i], count)]
            .into_iter()
            .filter(|(_, from, to)| to > from)
            .collect();
        if parts.len() > 1 {
            let labels: String = parts.iter().map(|(name, ..)| format!("[{name}{i}s]")).collect();
            graph.push(format!("[v{i}]split={}{labels}", parts.len()));
            for (name, from, to) in &parts {
                graph.push(format!(
                    "[{name}{i}s]trim=start_frame={from}:end_frame={to},setpts=PTS-STARTPTS,fps={fps}[{name}{i}]"
                ));
            }
        }
        let whole = |name: &str| {
            if parts.len() > 1 { format!("[{name}{i}]") } else { format!("[v{i}]") }
        };
        if let Some(cross) = &clip.crossing {
            let before = if i == 0 {
                // Le premier plan sort du noir.
                let length = head as f64 / fps as f64;
                graph.push(format!("color=c=black:s={w}x{h}:r={fps}:d={length:.6},format=yuv420p,setsar=1[noir]"));
                "[noir]".to_owned()
            } else {
                format!("[t{}]", i - 1)
            };
            let model = clips + montage.sounds.len() + curves + models.len();
            graph.push(crossing(&cross.look, &before, &whole("h"), model, i, (w, h), fps, head));
            if let Look::Template(template) = &cross.look {
                models.push(template);
            }
            film.push(format!("[x{i}]"));
        }
        if frames[i] > head {
            film.push(whole("c"));
        }
    }

    let mut shaped: Vec<&PathBuf> = Vec::new();
    for (n, sound) in montage.sounds.iter().enumerate() {
        inputs.extend(args!["-ss", seconds(sound.in_ms), "-t", seconds(sound.duration_ms), "-i", sound.path.display()]);
        if sound.envelope.is_empty() {
            graph.push(sound_filter(clips + n, sound.duration_ms, sound.volume, sound.start_ms, &format!("s{n}")));
        } else {
            let curve = clips + montage.sounds.len() + shaped.len();
            shaped.push(&envelopes[n]);
            let length = seconds(sound.duration_ms);
            // Une fin exacte : une courbe infinie peut bloquer la multiplication.
            graph.push(format!(
                "[{curve}:a:0]aresample=48000,pan=stereo|c0=c0|c1=c0,apad=pad_dur=0.1,atrim=duration={length},asetpts=PTS-STARTPTS[c{n}e]"
            ));
            graph.push(format!(
                "[{}:a:0]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,atrim=duration={length},asetpts=PTS-STARTPTS[b{n}e]",
                clips + n
            ));
            graph.push(format!("[b{n}e][c{n}e]amultiply,adelay={}:all=1[s{n}]", sound.start_ms));
        }
        mixed.push(format!("[s{n}]"));
    }
    for path in shaped {
        inputs.extend(args!["-f", "f32le", "-ar", ENVELOPE_RATE, "-ac", 1, "-i", path.display()]);
    }
    for (template, decoder) in models.iter().zip(decoders) {
        inputs.extend(template_input(template, decoder.as_deref()));
    }

    if mixed.is_empty() {
        graph.push(format!("anullsrc=r=48000:cl=stereo:d={end}[son]"));
    } else {
        // Un silence de longueur exacte : sans fin, ffmpeg ne s'arrête parfois jamais.
        graph.push(format!(
            "{}amix=inputs={}:normalize=0:duration=longest,alimiter=limit=0.95:level=0,apad=whole_dur={end},atrim=duration={end}[son]",
            mixed.concat(),
            mixed.len()
        ));
    }
    let mut all = inputs;
    if !with_picture {
        all.extend(args![
            "-filter_complex",
            graph.join(";"),
            "-map",
            "[son]",
            "-c:a",
            "libmp3lame",
            "-b:a",
            "256k",
            "-f",
            "mp3",
            target.display()
        ]);
        return all;
    }

    let written = if montage.captions.is_empty() || montage.look.style == CaptionStyle::None {
        String::new()
    } else {
        format!(",{}", subtitles::FILTER)
    };
    let closing = match montage.ending_ms.min(total) {
        0 => String::new(),
        ms => format!(",fade=t=out:st={}:d={}", seconds(total - ms), seconds(ms)),
    };
    let extra = seconds(total - montage.clips_ms());
    graph.push(format!(
        "{}concat=n={}:v=1:a=0,tpad=stop_mode=clone:stop_duration={extra}{written}{closing},split[film][vue]",
        film.concat(),
        film.len()
    ));
    graph.push("[vue]fps=2,scale=360:-2[apercu]".into());

    let export = &montage.export;
    let (preset, crf) = match export.quality {
        _ if export.draft => ("veryfast", 28),
        Quality::Light => ("medium", 26),
        Quality::Standard => ("medium", 22),
        Quality::High => ("medium", 18),
    };
    all.extend(args!["-filter_complex", graph.join(";"), "-map", "[film]", "-map", "[son]"]);
    all.extend(match export.codec {
        Codec::H264 => args!["-c:v", "libx264", "-preset", preset, "-crf", crf],
        // Même rendu à l'œil avec un chiffre plus haut. L'étiquette sert aux appareils Apple.
        Codec::H265 => args![
            "-c:v",
            "libx265",
            "-preset",
            preset,
            "-crf",
            crf + 4,
            "-tag:v",
            "hvc1",
            "-x265-params",
            "log-level=error"
        ],
    });
    all.extend(args![
        "-pix_fmt",
        "yuv420p",
        "-r",
        fps,
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        "-movflags",
        "+faststart",
        "-f",
        "mp4",
        target.display(),
        "-map",
        "[apercu]",
        "-c:v",
        "mjpeg",
        "-q:v",
        5,
        "-pix_fmt",
        "yuvj420p",
        "-f",
        "image2",
        "-update",
        1,
        "-atomic_writing",
        1,
        live.display(),
    ]);
    all
}

fn sound_filter(input: usize, duration_ms: u64, volume: f64, start_ms: u64, output: &str) -> String {
    format!(
        "[{input}:a:0]aresample=48000,aformat=channel_layouts=stereo,atrim=duration={},asetpts=PTS-STARTPTS,volume={volume:.3},adelay={start_ms}:all=1[{output}]",
        seconds(duration_ms)
    )
}
