//! Bibliothèque de clips : miniatures et planches d'aperçus (fabrication, clés, chemins, annonce « prête »).
//! Avant dans capture.rs, qui ne s'en sert qu'après l'assemblage d'un clip ; main.rs, front.rs et preview.rs
//! recomposaient chacun une partie des chemins.
use crate::config::Config;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Écart entre deux images de la planche d'aperçus : 2 s (une image clé sur deux secondes), plus pour un
/// long REC (100 images au plus).
pub fn strip_step(secs: f64) -> f64 {
    (secs / 100.0).max(2.0)
}

/// Planche d'aperçus d'un clip (« clé~p2.jpg » à côté de sa miniature) : une image de 256x144 toutes les
/// `strip_step` secondes, 10 par rangée. Seules les images clés sont décodées (une toutes les 2 s) :
/// mesuré sur 48 s en 1080p60, 0,5 s de processeur une seule fois, 38 Ko. Priorité « inactive ».
pub fn make_strip(cfg: &Config, clip: &Path) -> bool {
    let secs = crate::capture::probe(cfg, clip).secs;
    if secs <= 0.0 {
        return false;
    }
    let iv = strip_step(secs);
    let rows = ((secs / iv).floor() as u32 + 1).div_ceil(10);
    let mut c = crate::capture::ffmpeg(cfg);
    c.creation_flags(crate::proc::hidden(crate::proc::Priority::Idle));
    c.args(["-loglevel", "quiet", "-skip_frame", "nokey", "-i"]).arg(clip);
    // 256x144 en JPEG q 3, réduit en lanczos (avant : 160x90 en q 6, flou dès 125 % et pâteux).
    let (w, h) = (crate::preview::TW, crate::preview::TH);
    c.args(["-an", "-sn", "-vf", &format!("fps=1/{iv},scale={w}:{h}:force_original_aspect_ratio=decrease:flags=lanczos,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,tile=10x{rows}"), "-frames:v", "1", "-q:v", "3", "-y"]);
    c.arg(strip_path(clip));
    let Ok(mut ch) = c.spawn() else { return false };
    let ok = ch.wait().is_ok_and(|s| s.success());
    if ok {
        let _ = std::fs::remove_file(dir().join(format!("{}~p.jpg", thumb_key(clip)))); // ancienne planche 160x90
    }
    ok
}

/// Clé des miniatures d'un clip : sa date de création (pas de 100 ns), qui ne change pas quand on le renomme.
/// Avant : le nom du fichier. Deux clips renommés pareil (dans deux dossiers de jeu) partageaient une miniature,
/// et un clip renommé avant la fin de sa miniature (faite après la partie) la perdait.
pub fn thumb_key(clip: &Path) -> String {
    use std::os::windows::fs::MetadataExt;
    std::fs::metadata(clip).map_or_else(|_| clip.file_stem().unwrap_or_default().to_string_lossy().into_owned(), |m| format!("c{:x}", m.creation_time()))
}

/// Fabrique la miniature d'un clip (image à 1 s, sinon la première), à priorité « inactive ».
pub fn make_thumb(cfg: &Config, clip: &Path) -> bool {
    // Une seule fabrication à la fois par clip : l'onglet Vidéos, rafraîchi à l'annonce du clip, la demandait
    // aussi (deux ffmpeg écrivant le même fichier).
    static BUSY: Mutex<Vec<PathBuf>> = Mutex::new(vec![]);
    {
        let mut b = BUSY.lock().unwrap();
        if b.iter().any(|p| p == clip) {
            return false;
        }
        b.push(clip.to_path_buf());
    }
    let ok = make_thumb_now(cfg, clip);
    BUSY.lock().unwrap().retain(|p| p != clip);
    ok
}

/// Fonction prévenue quand une miniature est prête (main.rs : l'onglet Vidéos et la barre la relisent).
pub static ON_THUMB: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>> = std::sync::OnceLock::new();

pub fn thumbs_ready() {
    if let Some(f) = ON_THUMB.get() {
        f();
    }
}

fn make_thumb_now(cfg: &Config, clip: &Path) -> bool {
    let out = thumb_path(clip);
    let _ = std::fs::create_dir_all(dir());
    for at in ["1", "0"] {
        let mut t = crate::capture::ffmpeg(cfg);
        t.creation_flags(crate::proc::hidden(crate::proc::Priority::Idle));
        // 640 px de large en JPEG q 3, réduit en lanczos : net sur la grande vignette de l'accueil et à 150 %.
        // Avant : 320 px, qualité JPEG par défaut de ffmpeg (blocs visibles), agrandi à l'écran.
        t.args(["-loglevel", "quiet", "-threads", "1", "-ss", at, "-i"]).arg(clip).args(["-frames:v", "1", "-vf", "scale=640:-2:flags=lanczos", "-q:v", "3", "-y"]).arg(&out);
        if crate::capture::run_now(t) && out.exists() {
            let _ = std::fs::remove_file(dir().join(format!("{}.jpg", thumb_key(clip)))); // ancienne miniature 320 px
            return true;
        }
    }
    false
}

/// Miniatures absentes (cache effacé, clip enregistré par une autre copie de Clipper, ancien clip) : refaites
/// une à une en tâche de fond, jamais pendant un jeu plein écran. Avant, une miniature manquante le restait
/// pour toujours. Annoncées (`thumbs_ready`) si au moins une a été faite. Une seule tournée à la fois.
pub fn make_missing_thumbs(cfg: &Config, clips: &[PathBuf]) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::Relaxed) {
        return;
    }
    let mut made = 0;
    for clip in clips.iter().filter(|c| !thumb_path(c).exists()) {
        while crate::foreground::fullscreen_foreground() {
            std::thread::sleep(Duration::from_secs(5));
        }
        made += usize::from(make_thumb(cfg, clip));
    }
    if made > 0 {
        crate::log(&format!("miniatures refaites : {made}"));
        thumbs_ready();
    }
    BUSY.store(false, Ordering::Relaxed);
}

/// Dossier des miniatures et planches (à côté de la configuration).
fn dir() -> PathBuf {
    crate::config::dir().join("thumbs")
}

/// Miniature d'une clé (`thumb_key`) : seule règle de nommage, aussi utilisée par l'interface.
pub fn thumb_of_key(key: &str) -> PathBuf {
    // « -2 » : miniatures de 640 px (avant 320) ; les anciennes sont refaites une fois, en tâche de fond.
    dir().join(format!("{key}-2.jpg"))
}

/// Miniature d'un clip (onglet Vidéos, barre).
pub fn thumb_path(clip: &Path) -> PathBuf {
    thumb_of_key(&thumb_key(clip))
}

/// Fichier de la planche d'aperçus d'un clip.
pub fn strip_path(clip: &Path) -> PathBuf {
    dir().join(format!("{}~p2.jpg", thumb_key(clip)))
}

/// Miniature et planche d'un clip, à relever AVANT de le supprimer (la clé se lit sur le fichier).
pub fn images(clip: &Path) -> [PathBuf; 2] {
    [thumb_path(clip), strip_path(clip)]
}

/// Efface la miniature et la planche relevées par `images` (clip supprimé), et ses marque-pages.
pub fn forget(images: &[PathBuf; 2]) {
    for f in images {
        let _ = std::fs::remove_file(f);
    }
    if let Some(key) = images[0].file_stem().map(|s| s.to_string_lossy().trim_end_matches("-2").to_string()) {
        for kind in [MARKS, KILLS] {
            let _ = std::fs::remove_file(dir().join(format!("{key}.{kind}")));
        }
    }
}

/// Instants d'un clip à côté de sa miniature (« clé.marks », « clé.kills »), une durée en secondes par ligne :
/// marque-pages posés au raccourci, kills trouvés par highlights.rs.
pub const MARKS: &str = "marks";
pub const KILLS: &str = "kills";

pub fn write_times(clip: &Path, kind: &str, secs: &[f64]) {
    let _ = std::fs::create_dir_all(dir());
    let _ = std::fs::write(dir().join(format!("{}.{kind}", thumb_key(clip))), secs.iter().map(|s| format!("{s:.2}\n")).collect::<String>());
}

/// None : fichier absent (pour les kills : pas encore cherchés).
pub fn read_times(clip: &Path, kind: &str) -> Option<Vec<f64>> {
    std::fs::read_to_string(dir().join(format!("{}.{kind}", thumb_key(clip)))).ok().map(|t| t.lines().filter_map(|l| l.trim().parse().ok()).collect())
}

/// Miniature et planche d'avant la clé par date (nommées comme le fichier) : renommées une fois à la clé.
pub fn migrate_thumbs(clip: &Path) {
    migrate_in(&dir(), clip);
}

fn migrate_in(dir: &Path, clip: &Path) {
    let stem = clip.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let key = thumb_key(clip);
    if key == stem {
        return;
    }
    for suffix in [".jpg", "~p.jpg"] {
        let (old, new) = (dir.join(format!("{stem}{suffix}")), dir.join(format!("{key}{suffix}")));
        if !new.exists() && old.exists() {
            let _ = std::fs::rename(old, new);
        }
    }
}

/// Nom d'un clip : jeu, REC le cas échéant, date et heure (« VALORANT 06-12-2026 00h37 »,
/// « VALORANT REC 06-12-2026 00h37 »). `t` : année, mois, jour, heure, minute.
pub fn clip_name(game: &str, rec: bool, t: (u16, u16, u16, u16, u16)) -> String {
    let (y, mo, d, h, mi) = t;
    let game = if game.trim().is_empty() { "Clip" } else { game.trim() };
    format!("{game}{} {d:02}-{mo:02}-{y:04} {h:02}h{mi:02}", if rec { " REC" } else { "" })
}

/// Titre lisible d'un clip nommé par Clipper : « VALORANT 06-12-2026 22h15 » -> « VALORANT » (la date et
/// l'heure sont affichées à part). Tout autre nom reste tel quel.
pub fn clip_title(stem: &str) -> &str {
    let mut it = stem.rsplitn(3, ' ');
    let (time, date, game) = (it.next().unwrap_or(""), it.next().unwrap_or(""), it.next().unwrap_or(""));
    let is_time = time.len() == 5 && time.as_bytes()[2] == b'h';
    let is_date = date.len() == 10 && date.as_bytes()[2] == b'-' && date.as_bytes()[5] == b'-';
    if is_time && is_date && !game.is_empty() { game } else { stem }
}

/// Un REC, d'après son nom (ancien « REC 2026-… » ou nouveau « Jeu REC 06-… »).
pub fn is_rec(stem: &str) -> bool {
    stem.starts_with("REC ") || stem.contains(" REC ")
}

/// Dossier « Clipper » choisi ou à créer : les dossiers de jeu vont dedans (comme le dossier NVIDIA).
pub fn clipper_dir(dir: &Path) -> PathBuf {
    if dir.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("clipper")) { dir.to_path_buf() } else { dir.join("Clipper") }
}

/// Dossier des clips qui n'est pas un dossier « Clipper » (« G:\ » choisi avant la 1.5) : les clips de Clipper
/// qu'il contient (« Clip … », « REC … », à la racine ou dans un dossier de jeu) passent dans « G:\Clipper\… »,
/// par simple renommage (même disque, rien n'est recopié ; les miniatures suivent, leur clé est la date de
/// création). Les autres fichiers ne bougent pas. Renvoie le nouveau dossier, ou None s'il n'y a rien à faire.
pub fn move_into_clipper_dir(out: &Path) -> Option<PathBuf> {
    let new = clipper_dir(out);
    if new == out {
        return None;
    }
    let ours = |n: &str| {
        let ext = Path::new(n).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        (n.starts_with("Clip ") || n.starts_with("REC ")) && ["mp4", "mkv", "mov"].contains(&ext.as_str())
    };
    let mut moved = 0;
    let take = |from: &Path, to: &Path| {
        let dest = to.join(from.file_name().unwrap_or_default());
        usize::from(std::fs::create_dir_all(to).is_ok() && !dest.exists() && std::fs::rename(from, &dest).is_ok())
    };
    for e in std::fs::read_dir(out).into_iter().flatten().flatten() {
        let (p, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            if p == new {
                continue;
            }
            // REC raté gardé en morceaux : tout le dossier.
            if name.starts_with("REC ") && name.ends_with("(non assemblé)") {
                let dest = new.join(&name);
                if std::fs::create_dir_all(&new).is_ok() && !dest.exists() && std::fs::rename(&p, &dest).is_ok() {
                    moved += 1;
                }
                continue;
            }
            let clips: Vec<PathBuf> = std::fs::read_dir(&p).into_iter().flatten().flatten().filter(|f| ours(&f.file_name().to_string_lossy())).map(|f| f.path()).collect();
            for c in &clips {
                moved += take(c, &new.join(&name));
            }
            if !clips.is_empty() {
                let _ = std::fs::remove_dir(&p); // seulement s'il est vide
            }
        } else if ours(&name) {
            moved += take(&p, &new);
        }
    }
    if moved > 0 {
        crate::log(&format!("dossier des clips : {moved} clip(s) ou dossier(s) rangés dans {}", new.display()));
    }
    Some(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_titles_drop_the_date_shown_elsewhere() {
        assert_eq!(super::clip_title("VALORANT 06-12-2026 22h15"), "VALORANT");
        assert_eq!(super::clip_title("Rocket League REC 06-12-2026 22h15"), "Rocket League REC");
        assert_eq!(super::clip_title("Mon super clip"), "Mon super clip");
    }

    #[test]
    fn clip_names_carry_the_game_and_the_date() {
        assert_eq!(clip_name("VALORANT", false, (2026, 12, 6, 0, 37)), "VALORANT 06-12-2026 00h37");
        assert_eq!(clip_name("The Last of Us Part I", true, (2026, 1, 2, 21, 5)), "The Last of Us Part I REC 02-01-2026 21h05");
        assert_eq!(clip_name(" ", false, (2026, 1, 2, 3, 4)), "Clip 02-01-2026 03h04");
        assert!(is_rec("VALORANT REC 02-01-2026 21h05") && is_rec("REC 2026-11-07 21-14-03") && !is_rec("VALORANT 02-01-2026 21h05"));
    }

    #[test]
    fn old_clips_move_into_a_clipper_folder() {
        let d = std::env::temp_dir().join(format!("clipper-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for (f, body) in [("VALORANT/Clip 1.mp4", "a"), ("VALORANT/notes.txt", "n"), ("Clip 0.mp4", "b"), ("Perso/vacances.mp4", "c"), ("REC 1 (non assemblé)/000000.ts", "t")] {
            std::fs::create_dir_all(d.join(f).parent().unwrap()).unwrap();
            std::fs::write(d.join(f), body).unwrap();
        }
        assert_eq!(clipper_dir(&d.join("Clipper")), d.join("Clipper"));
        let new = move_into_clipper_dir(&d).unwrap();
        assert_eq!(new, d.join("Clipper"));
        assert_eq!(std::fs::read_to_string(new.join("VALORANT/Clip 1.mp4")).unwrap(), "a");
        assert!(new.join("Clip 0.mp4").exists() && new.join("REC 1 (non assemblé)/000000.ts").exists());
        // Ce qui n'est pas un clip de Clipper reste où il était.
        assert!(d.join("VALORANT/notes.txt").exists() && d.join("Perso/vacances.mp4").exists() && !new.join("Perso").exists());
        assert_eq!(move_into_clipper_dir(&new), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn missing_clip_falls_back_to_its_file_name() {
        assert_eq!(thumb_key(Path::new(r"C:\nulle-part\Clip 2026.mp4")), "Clip 2026");
    }

    #[test]
    fn key_is_the_creation_date_and_survives_a_rename() {
        let d = std::env::temp_dir().join("clipper-library-test");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("avant.mp4"), d.join("après.mp4"));
        std::fs::write(&a, b"x").unwrap();
        let key = thumb_key(&a);
        assert!(key.starts_with('c'), "{key}");
        std::fs::rename(&a, &b).unwrap();
        assert_eq!(thumb_key(&b), key);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn old_name_based_images_move_to_the_key() {
        let d = std::env::temp_dir().join("clipper-library-migrate");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let clip = d.join("Clip 1.mp4");
        std::fs::write(&clip, b"x").unwrap();
        std::fs::write(d.join("Clip 1.jpg"), b"t").unwrap();
        std::fs::write(d.join("Clip 1~p.jpg"), b"p").unwrap();
        migrate_in(&d, &clip);
        let key = thumb_key(&clip);
        assert!(d.join(format!("{key}.jpg")).exists() && d.join(format!("{key}~p.jpg")).exists());
        assert!(!d.join("Clip 1.jpg").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
