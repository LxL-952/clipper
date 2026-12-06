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
    // Valorant : le bandeau de kill sur l'image (précis). Les autres jeux : les pics du son.
    if !is_valorant(clip) {
        return loud_moments(cfg, clip);
    }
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
    let share = cfg.share_detection == Some(true);
    let mut hits: Vec<f64> = vec![];
    for (i, (px, t)) in out.stdout.chunks_exact(N * N).zip(&keys).enumerate() {
        let score = ring_score(px);
        if score > SEUIL {
            hits.push(t - start);
        }
        // Partage accepté : les cas utiles pour régler le seuil (bandeaux et presque-bandeaux).
        if share && score > SEUIL / 2.0 {
            keep_sample(px, score, i);
        }
    }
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


/// Tous les autres jeux : moments forts au son, sans réglage par jeu. Un kill, un but, une explosion ou un cri
/// au micro sont des pics : fenêtres de 0,25 s nettement plus fortes que le niveau habituel du clip (médiane),
/// les plus fortes d'abord, espacées d'au moins 6 s, 6 au plus. Approximatif, mais valable pour tous les jeux.
fn loud_moments(cfg: &Config, clip: &Path) -> Vec<f64> {
    const RATE: usize = 4000;
    const WIN: usize = RATE / 4;
    let tracks = crate::capture::playable(&crate::capture::probe(cfg, clip)).1;
    if tracks == 0 {
        return vec![];
    }
    let ins: String = (0..tracks).map(|i| format!("[0:a:{i}]")).collect();
    let out = crate::capture::ffmpeg(cfg)
        .creation_flags(crate::proc::hidden(crate::proc::Priority::Idle))
        .args(["-v", "error", "-i"])
        .arg(clip)
        .args(["-filter_complex", &format!("{ins}amix=inputs={tracks}:normalize=0,aresample={RATE}[a]"), "-map", "[a]", "-ac", "1", "-f", "s16le", "-"])
        .stdout(std::process::Stdio::piped())
        .output();
    let Ok(out) = out else { return vec![] };
    let db: Vec<f32> = out
        .stdout
        .chunks_exact(WIN * 2)
        .map(|w| {
            let e = w.chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])).powi(2)).sum::<f32>() / WIN as f32;
            10.0 * (e.max(1.0) / 32768f32.powi(2)).log10()
        })
        .collect();
    let found = peaks(&db, 0.25);
    // Partage accepté : seulement le volume, un nombre en dB par quart de seconde (aucun son, aucune voix), et
    // les moments trouvés en tête : de quoi régler les seuils pour tous les jeux.
    if cfg.share_detection == Some(true) {
        let txt = format!("# moments {found:?}
{}", db.iter().map(|d| format!("{d:.0}
")).collect::<String>());
        keep_shared("son", "niveaux.txt", txt.as_bytes());
    }
    crate::log(&format!("moments forts (son) : {} dans {}", found.len(), clip.display()));
    found
}

/// Débuts des pics (en secondes, `step` s par valeur) : 9 dB au-dessus de la médiane et au-dessus de -28 dB.
fn peaks(db: &[f32], step: f64) -> Vec<f64> {
    let mut sorted = db.to_vec();
    sorted.sort_by(f32::total_cmp);
    let Some(&median) = sorted.get(sorted.len() / 2) else { return vec![] };
    let hot = |d: f32| d > median + 9.0 && d > -28.0;
    // (début, crête) de chaque suite de fenêtres fortes.
    let mut runs: Vec<(f64, f32)> = vec![];
    for (i, &d) in db.iter().enumerate() {
        if !hot(d) {
            continue;
        }
        match runs.last_mut() {
            Some(r) if i > 0 && hot(db[i - 1]) => r.1 = r.1.max(d),
            _ => runs.push((i as f64 * step, d)),
        }
    }
    runs.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut kept: Vec<f64> = vec![];
    for (t, _) in runs {
        if kept.len() < 6 && kept.iter().all(|k| (k - t).abs() >= 6.0) {
            kept.push(t);
        }
    }
    kept.sort_by(f64::total_cmp);
    kept
}

/// Extrait partagé (option « Aider à améliorer la détection ») : le carré 80x80 en gris, en PGM, nommé par son
/// score (« 042-…pgm »), dans « partage » à côté de la configuration. Rien d'autre : ni image entière, ni son,
/// ni nom de clip. 500 au plus, les plus anciens partent.
fn keep_sample(px: &[u8], score: f32, i: usize) {
    let mut data = format!("P5 {N} {N} 255\n").into_bytes();
    data.extend_from_slice(px);
    keep_shared(&format!("{:03}", score.clamp(0.0, 999.0) as u32), &format!("{i}.pgm"), &data);
}

/// Écrit un extrait partagé « <préfixe>-<instant>-<suite> » dans « partage », 500 au plus (les plus anciens partent).
fn keep_shared(prefix: &str, suffix: &str, data: &[u8]) {
    let dir = crate::config::dir().join("partage");
    let _ = std::fs::create_dir_all(&dir);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let _ = std::fs::write(dir.join(format!("{prefix}-{stamp}-{suffix}")), data);
    let mut files: Vec<_> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    if files.len() > 500 {
        files.sort_by_key(|p| p.file_name().and_then(|n| n.to_str()).and_then(|n| n.split('-').nth(1)).and_then(|s| s.parse::<u128>().ok()).unwrap_or(0));
        files.iter().take(files.len() - 500).for_each(|p| drop(std::fs::remove_file(p)));
    }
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

/// Vidéo de départ d'un export (Discord, vertical) : le clip entier, ou seulement ses moments forts.
pub fn source(cfg: &Config, clip: &Path, kills: bool) -> Result<PathBuf, String> {
    if kills { export(cfg, clip) } else { Ok(clip.to_path_buf()) }
}

/// Version courte du clip, à côté de lui (« … (moments forts).mp4 ») : seulement les kills.
pub fn export(cfg: &Config, clip: &Path) -> Result<PathBuf, String> {
    let pr = crate::capture::probe(cfg, clip);
    let spans = spans(&kills_of(cfg, clip), pr.secs);
    if spans.is_empty() {
        return Err("Aucun moment fort repéré dans ce clip.".into());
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
    fn loud_bursts_are_moments_quiet_noise_is_not() {
        // Fond à -40 dB, deux pics à -15 dB (à 5 s et 20 s), un troisième trop proche du premier.
        let mut db = vec![-40.0f32; 120];
        for i in [20, 21, 22, 26, 80] {
            db[i] = -15.0;
        }
        assert_eq!(peaks(&db, 0.25), vec![5.0, 20.0]);
        assert!(peaks(&[-40.0; 50], 0.25).is_empty());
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
        println!("son : {:?}", loud_moments(&cfg, Path::new(&clip)));
        if std::env::var("CLIPPER_EXPORT").is_ok() {
            cfg.encoder = "h264_nvenc".into();
            let t = std::time::Instant::now();
            let out = export(&cfg, Path::new(&clip)).unwrap();
            println!("{} en {:.1} s", out.display(), t.elapsed().as_secs_f32());
        }
    }
}
