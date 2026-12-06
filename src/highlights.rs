//! Moments forts : les kills d'un clip Valorant, repérés sur l'image déjà enregistrée (jamais dans le jeu :
//! ni mémoire, ni injection), puis une version courte du clip qui ne garde que ces passages.
//!
//! Le bandeau de kill de Valorant a toujours, quel que soit le skin de l'arme, un fin anneau blanc à la même
//! place (centre en bas, à 80 % de la hauteur) et de la même taille (relative à la hauteur de l'image). Il
//! reste ~3 s à l'écran : une image clé sur deux secondes suffit, donc seules les images clés sont décodées
//! (~30 pour une minute), à priorité « inactive ».
use crate::config::Config;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};

/// Côté du carré analysé, en pixels (le bandeau y est réduit).
const N: usize = 80;
/// Score d'anneau au-dessus duquel il y a un bandeau (mesuré : kills 21 à 142, autres images 14 au plus).
const SEUIL: f32 = 18.0;
/// Gardé avant et après chaque kill dans la version « moments forts ».
const AVANT: f64 = 4.0;
const APRES: f64 = 2.0;

/// Clip de Valorant : rangé dans le dossier du jeu, ou nommé d'après lui.
pub fn is_valorant(clip: &Path) -> bool {
    let up = |s: Option<&std::ffi::OsStr>| s.is_some_and(|s| s.to_string_lossy().to_uppercase().starts_with("VALORANT"));
    up(clip.parent().and_then(|p| p.file_name())) || up(clip.file_name())
}

/// Meilleur contraste d'un anneau centré dans l'image `N`x`N` en gris : luminosité sur le cercle moins la
/// plus claire des deux couronnes voisines (un trait fin et clair, pas un mur clair). Rayons 24 à 36 % de N.
pub fn ring_score(px: &[u8]) -> f32 {
    let c = (N as f32 - 1.0) / 2.0;
    let (r0, r1) = (N as f32 * 0.24, N as f32 * 0.36);
    // Seulement les pixels de la couronne utile, distance au centre calculée une fois (pas une par rayon).
    let band: Vec<(f32, f32)> = (0..N * N)
        .filter_map(|i| {
            let d = (((i % N) as f32 - c).powi(2) + ((i / N) as f32 - c).powi(2)).sqrt();
            (d > r0 - 3.5 && d < r1 + 3.5).then(|| (d, f32::from(px[i])))
        })
        .collect();
    let steps = ((r1 - r0) / 0.5) as usize;
    (0..=steps)
        .map(|k| {
            let r = r0 + k as f32 * 0.5;
            let mut s = [(0.0, 0.0); 3]; // sur le cercle, couronne intérieure, couronne extérieure
            for &(d, v) in &band {
                let slot = if (d - r).abs() <= 0.8 {
                    0
                } else if d > r - 3.5 && d < r - 1.8 {
                    1
                } else if d > r + 1.8 && d < r + 3.5 {
                    2
                } else {
                    continue;
                };
                s[slot] = (s[slot].0 + v, s[slot].1 + 1.0);
            }
            let mean = |(t, n): (f32, f32)| t / n.max(1.0);
            mean(s[0]) - mean(s[1]).max(mean(s[2]))
        })
        .fold(f32::MIN, f32::max)
}

/// Kills d'un clip, en secondes depuis son début. Deux images clés de suite avec le bandeau = un seul kill
/// (il reste ~3 s) ; le kill est placé une seconde avant la première.
pub fn kills(cfg: &Config, clip: &Path) -> Vec<f64> {
    // Instant de chaque image clé (lecture des paquets : rien n'est décodé), et début du fichier.
    let probe = std::process::Command::new(crate::capture::ffprobe(cfg))
        .creation_flags(crate::proc::hidden(crate::proc::Priority::Idle))
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "format=start_time:packet=pts_time,flags", "-of", "csv=p=0"])
        .arg(clip)
        .output();
    let Ok(probe) = probe else { return vec![] };
    let text = String::from_utf8_lossy(&probe.stdout);
    let mut keys = vec![];
    let mut start = 0.0;
    for l in text.lines() {
        match l.split_once(',') {
            Some((t, flags)) if flags.starts_with('K') => keys.extend(t.parse::<f64>().ok()),
            None => start = l.trim().parse().unwrap_or(0.0),
            _ => {}
        }
    }
    // Images clés seulement, le carré du bandeau réduit à N x N en gris.
    let out = crate::capture::ffmpeg(cfg)
        .creation_flags(crate::proc::hidden(crate::proc::Priority::Idle))
        .args(["-v", "error", "-skip_frame", "nokey", "-i"])
        .arg(clip)
        .args(["-map", "0:v:0", "-vf", &format!("crop=ih*0.2:ih*0.2:(iw-ih*0.2)/2:ih*0.7,scale={N}:{N}"), "-fps_mode", "passthrough"])
        .args(["-f", "rawvideo", "-pix_fmt", "gray", "-"])
        .stdout(std::process::Stdio::piped())
        .output();
    let Ok(out) = out else { return vec![] };
    let hits: Vec<f64> = out.stdout.chunks_exact(N * N).zip(&keys).filter(|(px, _)| ring_score(px) > SEUIL).map(|(_, t)| t - start).collect();
    let mut found: Vec<f64> = vec![];
    let mut last = f64::MIN;
    for t in hits {
        if t - last > 2.5 {
            found.push((t - 1.0).max(0.0));
        }
        last = t;
    }
    crate::log(&format!("moments forts : {} kill(s) dans {}", found.len(), clip.display()));
    found
}

/// Kills du clip : relus s'ils ont déjà été cherchés, sinon cherchés et gardés.
pub fn kills_of(cfg: &Config, clip: &Path) -> Vec<f64> {
    match crate::library::read_times(clip, crate::library::KILLS) {
        Some(k) => k,
        None => {
            let k = kills(cfg, clip);
            crate::library::write_times(clip, crate::library::KILLS, &k);
            k
        }
    }
}

/// Passages gardés : [kill - AVANT, kill + APRES], fusionnés quand ils se touchent.
fn spans(kills: &[f64], secs: f64) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = vec![];
    for &k in kills {
        let (a, b) = ((k - AVANT).max(0.0), (k + APRES).min(secs));
        match v.last_mut() {
            Some(l) if a <= l.1 => l.1 = l.1.max(b),
            _ => v.push((a, b)),
        }
    }
    v
}

/// Version courte du clip, à côté de lui (« … (moments forts).mp4 ») : seulement les kills.
pub fn export(cfg: &Config, clip: &Path) -> Result<PathBuf, String> {
    if !is_valorant(clip) {
        return Err("Moments forts : pour l'instant, seulement les clips de Valorant.".into());
    }
    let pr = crate::capture::probe(cfg, clip);
    let spans = spans(&kills_of(cfg, clip), pr.secs);
    if spans.is_empty() {
        return Err("Aucun kill repéré dans ce clip.".into());
    }
    let tracks = crate::capture::playable(&pr).1;
    let sel = spans.iter().map(|(a, b)| format!("between(t,{a:.2},{b:.2})")).collect::<Vec<_>>().join("+");
    let mut graph = format!("[0:v:0]select='{sel}',setpts=N/FRAME_RATE/TB[v]");
    if tracks > 0 {
        let ins: String = (0..tracks).map(|i| format!("[0:a:{i}]")).collect();
        graph += &format!(";{ins}amix=inputs={tracks}:normalize=0,aselect='{sel}',asetpts=N/SR/TB[a]");
    }
    let stem = clip.file_stem().unwrap_or_default().to_string_lossy();
    let out = clip.with_file_name(format!("{stem} (moments forts).mp4"));
    let mut c = crate::capture::ffmpeg(cfg);
    c.creation_flags(crate::proc::hidden(crate::proc::Priority::Below));
    c.args(["-loglevel", "error", "-i"]).arg(clip);
    c.args(["-filter_complex", &graph, "-map", "[v]"]);
    if tracks > 0 {
        c.args(["-map", "[a]", "-c:a", "aac", "-b:a", "160k"]);
    }
    let q: &[&str] = if cfg.encoder.contains("nvenc") {
        &["-c:v", "h264_nvenc", "-preset", "p4", "-rc", "vbr", "-cq", "21", "-b:v", "0"]
    } else if cfg.encoder.contains("amf") {
        &["-c:v", "h264_amf", "-rc", "qvbr", "-qvbr_quality_level", "23"]
    } else {
        &["-c:v", "libx264", "-preset", "veryfast", "-crf", "20"]
    };
    c.args(q).args(["-pix_fmt", "yuv420p", "-movflags", "+faststart", "-y"]).arg(&out);
    if !crate::capture::run_now(c) {
        let _ = std::fs::remove_file(&out);
        return Err("ffmpeg n'a pas pu faire la version moments forts.".into());
    }
    let kept: f64 = spans.iter().map(|(a, b)| b - a).sum();
    crate::log(&format!("moments forts : {} ({kept:.0} s gardées sur {:.0})", out.display(), pr.secs));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fin anneau clair sur fond moyen : détecté ; mur uni clair, ou disque plein : pas d'anneau.
    #[test]
    fn a_thin_bright_ring_is_a_kill_banner() {
        let c = (N as f32 - 1.0) / 2.0;
        let draw = |f: &dyn Fn(f32) -> u8| -> Vec<u8> {
            (0..N * N).map(|i| f((((i % N) as f32 - c).powi(2) + ((i / N) as f32 - c).powi(2)).sqrt())).collect()
        };
        let ring = draw(&|d| if (d - 19.5).abs() < 1.0 { 235 } else { 110 });
        assert!(ring_score(&ring) > SEUIL, "{}", ring_score(&ring));
        let wall = draw(&|_| 230);
        assert!(ring_score(&wall) < SEUIL);
        let disc = draw(&|d| if d < 25.0 { 230 } else { 90 });
        assert!(ring_score(&disc) < SEUIL, "{}", ring_score(&disc));
    }

    #[test]
    fn close_kills_share_one_passage() {
        assert_eq!(spans(&[10.0, 13.0, 40.0], 60.0), vec![(6.0, 15.0), (36.0, 42.0)]);
        assert_eq!(spans(&[1.0, 59.5], 60.0), vec![(0.0, 3.0), (55.5, 60.0)]);
    }

    #[test]
    fn valorant_clips_are_recognised_by_folder_or_name() {
        assert!(is_valorant(Path::new(r"F:\Clipper\VALORANT\VALORANT 06-12-2026 19h20.mp4")));
        assert!(is_valorant(Path::new(r"G:\Clipper\VALORANT\Clip 2026-12-06 00-37-29.mp4")));
        assert!(!is_valorant(Path::new(r"F:\Clipper\Fortnite\Fortnite 06-12-2026 19h20.mp4")));
    }

    /// Vrai clip (CLIPPER_KILLS=chemin) : affiche les kills trouvés.
    #[test]
    #[ignore = "lit un vrai clip"]
    fn live_kills() {
        let clip = std::env::var("CLIPPER_KILLS").expect("CLIPPER_KILLS");
        let mut cfg = Config::default();
        assert!(crate::capture::locate_ffmpeg(&cfg), "ffmpeg introuvable");
        println!("{:?}", kills(&cfg, Path::new(&clip)));
        if std::env::var("CLIPPER_EXPORT").is_ok() {
            cfg.encoder = "h264_nvenc".into();
            let t = std::time::Instant::now();
            let out = export(&cfg, Path::new(&clip)).unwrap();
            println!("{} en {:.1} s", out.display(), t.elapsed().as_secs_f32());
        }
    }
}
