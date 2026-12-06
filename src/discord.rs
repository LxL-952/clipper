//! « Pour Discord » : copie légère d'un clip, sous la limite d'envoi de Discord (10 Mo sans Nitro), copiée
//! dans le presse-papier comme un fichier (Ctrl+V dans Discord l'envoie). L'original ne change pas.
//! Le débit est calculé pour tenir dans la taille visée ; la définition et la cadence baissent quand le
//! débit devient trop faible pour rester net (mieux vaut un 720p net qu'un 1080p en blocs).
use crate::config::Config;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};

/// Réglages d'encodage pour un clip de `secs` secondes, sous `max_bytes`, depuis une vidéo de `src_h` lignes.
#[derive(Debug, PartialEq)]
pub struct Plan {
    pub video_kbps: u32,
    pub audio_kbps: u32,
    pub height: u32,
    pub fps: u32,
}

/// None : clip trop long pour la taille visée (image illisible).
pub fn plan(secs: f64, max_bytes: u64, src_h: u32, audio: bool) -> Option<Plan> {
    if secs <= 0.0 {
        return None;
    }
    // 8 % de marge : en-têtes du MP4 et petits écarts du débit de l'encodeur.
    let total = (max_bytes as f64 * 8.0 * 0.92 / secs / 1000.0) as u32;
    let audio_kbps = match (audio, total) {
        (false, _) => 0,
        (true, t) if t < 700 => 64,
        _ => 96,
    };
    let v = total.saturating_sub(audio_kbps);
    if v < 150 {
        return None;
    }
    let height = match v {
        4000.. => 1080,
        2000.. => 720,
        900.. => 480,
        _ => 360,
    }
    .min(src_h.max(360));
    let fps = if v >= 2500 { 60 } else { 30 };
    Some(Plan { video_kbps: v, audio_kbps, height, fps })
}

/// Hauteur de la vidéo d'un clip (ffprobe).
fn video_height(cfg: &Config, clip: &Path) -> u32 {
    std::process::Command::new(crate::capture::ffprobe(cfg))
        .creation_flags(crate::proc::hidden(crate::proc::Priority::Normal))
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=height", "-of", "csv=p=0"])
        .arg(clip)
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok())
        .unwrap_or(1080)
}

fn encoder_args(cfg: &Config, kbps: u32) -> Vec<String> {
    let (b, buf) = (format!("{kbps}k"), format!("{}k", kbps * 2));
    let mut a: Vec<String> = if cfg.encoder.contains("nvenc") {
        ["-c:v", "h264_nvenc", "-preset", "p6", "-tune", "hq", "-rc", "cbr", "-b:v", &b, "-maxrate", &b, "-bufsize", &buf].map(String::from).to_vec()
    } else if cfg.encoder.contains("amf") {
        ["-c:v", "h264_amf", "-quality", "quality", "-rc", "cbr", "-b:v", &b, "-maxrate", &b, "-bufsize", &buf].map(String::from).to_vec()
    } else {
        ["-c:v", "libx264", "-preset", "medium", "-b:v", &b, "-maxrate", &b, "-bufsize", &buf].map(String::from).to_vec()
    };
    a.extend(["-pix_fmt", "yuv420p", "-g", "120"].map(String::from));
    a
}

/// Fabrique la copie pour Discord et la met dans le presse-papier. Renvoie le fichier et sa taille.
pub fn export(cfg: &Config, clip: &Path, max_bytes: u64) -> Result<(PathBuf, u64), String> {
    let pr = crate::capture::probe(cfg, clip);
    let tracks = crate::capture::playable(&pr).1;
    let Some(mut p) = plan(pr.secs, max_bytes, video_height(cfg, clip), tracks > 0) else {
        let mb = max_bytes / 1_000_000;
        return Err(format!("Clip trop long pour {mb} Mo ({}) : l'image serait illisible.", crate::front::dur(pr.secs)));
    };
    let dir = crate::config::dir().join("discord");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    keep_recent(&dir, 9);
    let stem = clip.file_stem().unwrap_or_default().to_string_lossy();
    let out = dir.join(format!("{stem} (Discord).mp4"));
    // Deux essais au plus : si l'encodeur dépasse un peu, le second vise 15 % plus bas.
    for _ in 0..2 {
        let mut c = crate::capture::ffmpeg(cfg);
        c.creation_flags(crate::proc::hidden(crate::proc::Priority::Below));
        c.args(["-loglevel", "error", "-i"]).arg(clip);
        c.args(["-map", "0:v:0"]);
        if tracks > 0 {
            // Toutes les pistes de son (jeu, micro) mélangées en une : Discord n'en lit qu'une.
            c.args(["-filter_complex", &amix(tracks), "-map", "[a]"]);
            c.args(["-c:a", "aac", "-b:a", &format!("{}k", p.audio_kbps), "-ac", "2"]);
        }
        c.args(["-vf", &format!("scale=trunc(iw*sar/2)*2:ih,setsar=1,scale=-2:{}:flags=lanczos,fps={}", p.height, p.fps)]);
        c.args(encoder_args(cfg, p.video_kbps));
        c.args(["-movflags", "+faststart", "-y"]).arg(&out);
        if !crate::capture::run_now(c) {
            let _ = std::fs::remove_file(&out);
            return Err("ffmpeg n'a pas pu préparer la vidéo pour Discord.".into());
        }
        let size = std::fs::metadata(&out).map_or(u64::MAX, |m| m.len());
        crate::log(&format!("discord : {} en {}p{} à {} kb/s, {size} octets (limite {max_bytes})", out.display(), p.height, p.fps, p.video_kbps));
        if size <= max_bytes {
            copy_file_to_clipboard(&out)?;
            return Ok((out, size));
        }
        p.video_kbps = p.video_kbps * 85 / 100;
    }
    Err("La vidéo dépasse encore la taille visée. Essayez la version 50 Mo.".into())
}

/// Graphe de filtres d'une copie verticale 1080x1920 (TikTok, Shorts, Reels). `fill` : l'image entière au
/// milieu, sur un fond flou fait de la même image (rien n'est coupé) ; sinon recadrage au centre (le viseur
/// d'un FPS y reste, les bords sont perdus). Le fond flou est calculé en 270x480 puis agrandi : quelques
/// millisecondes par image au lieu d'un flou en pleine définition.
fn vertical_graph(fill: bool, tracks: usize) -> String {
    let v = if fill {
        "[0:v:0]scale=trunc(iw*sar/2)*2:ih,setsar=1,split[a][b];[a]scale=270:480:force_original_aspect_ratio=increase,crop=270:480,boxblur=8:2,eq=brightness=-0.08,scale=1080:1920[bg];\
         [b]scale=1080:-2:flags=lanczos[fg];[bg][fg]overlay=(W-w)/2:(H-h)/2,fps=60[v]"
            .to_string()
    } else {
        "[0:v:0]scale=trunc(iw*sar/2)*2:ih,setsar=1,crop=ih*9/16:ih,scale=1080:1920:flags=lanczos,fps=60[v]".to_string()
    };
    if tracks == 0 { v } else { format!("{v};{}", amix(tracks)) }
}

/// Pistes de son du clip mélangées en une seule, `[a]`.
fn amix(tracks: usize) -> String {
    let ins: String = (0..tracks).map(|i| format!("[0:a:{i}]")).collect();
    format!("{ins}amix=inputs={tracks}:normalize=0[a]")
}

/// Copie verticale d'un clip, à côté de lui (« … (vertical).mp4 »), en bonne qualité (pas de limite de
/// taille : TikTok accepte bien plus). L'original ne change pas.
pub fn vertical(cfg: &Config, clip: &Path, fill: bool) -> Result<PathBuf, String> {
    let pr = crate::capture::probe(cfg, clip);
    let tracks = crate::capture::playable(&pr).1;
    let stem = clip.file_stem().unwrap_or_default().to_string_lossy();
    let out = clip.with_file_name(format!("{stem} (vertical).mp4"));
    let mut c = crate::capture::ffmpeg(cfg);
    c.creation_flags(crate::proc::hidden(crate::proc::Priority::Below));
    c.args(["-loglevel", "error", "-i"]).arg(clip);
    c.args(["-filter_complex", &vertical_graph(fill, tracks), "-map", "[v]"]);
    if tracks > 0 {
        c.args(["-map", "[a]", "-c:a", "aac", "-b:a", "160k", "-ac", "2"]);
    }
    // Qualité constante, sans viser une taille : 12 Mb/s au plus, largement assez pour du 1080x1920.
    let q: Vec<&str> = if cfg.encoder.contains("nvenc") {
        vec!["-c:v", "h264_nvenc", "-preset", "p4", "-tune", "hq", "-rc", "vbr", "-cq", "21", "-b:v", "0", "-maxrate", "12M", "-bufsize", "24M"]
    } else if cfg.encoder.contains("amf") {
        vec!["-c:v", "h264_amf", "-quality", "quality", "-rc", "qvbr", "-qvbr_quality_level", "23", "-maxrate", "12M"]
    } else {
        vec!["-c:v", "libx264", "-preset", "medium", "-crf", "20", "-maxrate", "12M", "-bufsize", "24M"]
    };
    c.args(q).args(["-pix_fmt", "yuv420p", "-movflags", "+faststart", "-y"]).arg(&out);
    if !crate::capture::run_now(c) {
        let _ = std::fs::remove_file(&out);
        return Err("ffmpeg n'a pas pu faire la version verticale.".into());
    }
    crate::log(&format!("vertical ({}) : {}", if fill { "image entière" } else { "centre" }, out.display()));
    Ok(out)
}

/// Garde les `n` copies les plus récentes du dossier (les autres ont servi).
fn keep_recent(dir: &Path, n: usize) {
    let mut files: Vec<(std::time::SystemTime, PathBuf)> =
        std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, p) in files.into_iter().skip(n) {
        let _ = std::fs::remove_file(p);
    }
}

/// Met le fichier dans le presse-papier comme le fait l'Explorateur (Copier) : Ctrl+V le colle dans
/// Discord, un dossier, un mail…
pub fn copy_file_to_clipboard(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    use windows_sys::Win32::UI::Shell::DROPFILES;
    const CF_HDROP: u32 = 15;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let head = std::mem::size_of::<DROPFILES>();
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, head + wide.len() * 2);
        if h.is_null() {
            return Err("presse-papier : mémoire refusée".into());
        }
        let p = GlobalLock(h).cast::<u8>();
        let df = DROPFILES { pFiles: head as u32, pt: std::mem::zeroed(), fNC: 0, fWide: 1 };
        std::ptr::write_unaligned(p.cast::<DROPFILES>(), df);
        std::ptr::copy_nonoverlapping(wide.as_ptr().cast::<u8>(), p.add(head), wide.len() * 2);
        GlobalUnlock(h);
        // Le presse-papier peut être tenu un instant par un autre programme : quelques essais.
        let mut open = false;
        for _ in 0..10 {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                open = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        if !open {
            GlobalFree(h);
            return Err("Presse-papier occupé par un autre programme.".into());
        }
        EmptyClipboard();
        let ok = !SetClipboardData(CF_HDROP, h).is_null();
        CloseClipboard();
        if !ok {
            GlobalFree(h);
            return Err("Presse-papier : copie refusée.".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vrai clip de 40 s en 1080p60 à 30 Mb/s avec deux pistes de son (≈ 150 Mo) : la copie tient sous 10 Mo
    /// et finit dans le presse-papier.
    #[test]
    #[ignore = "encode avec ffmpeg et écrit le presse-papier"]
    fn live_export_fits_and_is_copied() {
        let d = std::env::temp_dir().join(format!("clipper-discord-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let clip = d.join("VALORANT 06-12-2026 00h37.mp4");
        let ok = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=1920x1080:rate=60", "-f", "lavfi", "-i", "sine=f=440", "-f", "lavfi", "-i", "sine=f=660"])
            .args(["-t", "40", "-map", "0:v", "-map", "1:a", "-map", "2:a", "-c:v", "h264_nvenc", "-b:v", "30M", "-c:a", "aac", "-y"])
            .arg(&clip)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok);
        let mut cfg = Config::default();
        cfg.encoder = "h264_nvenc".into();
        let t = std::time::Instant::now();
        let (out, size) = export(&cfg, &clip, 10_000_000).unwrap();
        println!("{} : {size} octets en {:.1} s", out.display(), t.elapsed().as_secs_f32());
        assert!(size <= 10_000_000 && size > 3_000_000, "{size}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Vrai clip 1080p60 avec deux pistes : les deux versions verticales font 1080x1920, durée et son gardés.
    #[test]
    #[ignore = "encode avec ffmpeg"]
    fn live_vertical_is_1080x1920() {
        let d = std::env::temp_dir().join(format!("clipper-vertical-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let clip = d.join("VALORANT 06-12-2026 00h37.mp4");
        let ok = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=1920x1080:rate=60", "-f", "lavfi", "-i", "sine=f=440", "-f", "lavfi", "-i", "sine=f=660"])
            .args(["-t", "12", "-map", "0:v", "-map", "1:a", "-map", "2:a", "-c:v", "h264_nvenc", "-b:v", "30M", "-c:a", "aac", "-y"])
            .arg(&clip)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok);
        let mut cfg = Config::default();
        cfg.encoder = "h264_nvenc".into();
        for fill in [false, true] {
            let t = std::time::Instant::now();
            let out = vertical(&cfg, &clip, fill).unwrap();
            let o = std::process::Command::new("ffprobe")
                .args(["-v", "error", "-show_entries", "stream=codec_type,width,height:format=duration", "-of", "compact=p=0"])
                .arg(&out)
                .output()
                .unwrap();
            let s = String::from_utf8_lossy(&o.stdout).to_string();
            println!("fill={fill} : {:.1} s, {} octets\n{s}", t.elapsed().as_secs_f32(), std::fs::metadata(&out).unwrap().len());
            assert!(s.contains("width=1080|height=1920") && s.contains("codec_type=audio"), "{s}");
            let secs: f64 = s.lines().find_map(|l| l.strip_prefix("duration=")).and_then(|v| v.parse().ok()).unwrap();
            assert!((secs - 12.0).abs() < 0.2, "{secs}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn short_clips_stay_sharp_long_ones_shrink() {
        // 15 s sous 10 Mo : ≈ 4,8 Mb/s, 1080p60.
        let p = plan(15.0, 10_000_000, 1080, true).unwrap();
        assert_eq!((p.height, p.fps, p.audio_kbps), (1080, 60, 96));
        // 60 s sous 10 Mo : ≈ 1,1 Mb/s, 480p30.
        let p = plan(60.0, 10_000_000, 1080, true).unwrap();
        assert_eq!((p.height, p.fps), (480, 30));
        // 60 s sous 50 Mo : 1080p60.
        assert_eq!(plan(60.0, 50_000_000, 1080, true).unwrap().height, 1080);
        // Jamais plus grand que la source.
        assert_eq!(plan(10.0, 50_000_000, 720, true).unwrap().height, 720);
        // 10 min sous 10 Mo : illisible, refusé.
        assert_eq!(plan(600.0, 10_000_000, 1080, true), None);
        // La taille visée tient, son compris (sans la marge, l'encodeur pourrait dépasser).
        let p = plan(42.0, 10_000_000, 1080, true).unwrap();
        assert!(f64::from(p.video_kbps + p.audio_kbps) * 1000.0 * 42.0 / 8.0 <= 10_000_000.0 * 0.92 + 1.0);
    }
}
