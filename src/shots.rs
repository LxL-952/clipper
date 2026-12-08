//! Rendus hors écran de l'interface (tests) : chaque onglet est dessiné dans un fichier, sans fenêtre,
//! avec les mêmes données d'exemple que le mode démo de l'ancienne page — pour comparer les deux à l'œil.
//! `cargo test shots -- --ignored` ; images dans le dossier donné par CLIPPER_SHOTS.
use crate::front::{Front, Tab};
use crate::gfx::Canvas;
use crate::widgets::{Input, Ui, UiState};
use crate::event::{CleanScan, Event, Toast, Video};
use serde_json::{Value, json};
use std::sync::Arc;

fn demo() -> Value {
    json!({"page": "index", "tab": null,
        "config": {"buffer_secs": 180, "clip": {"height": 1080, "fps": 60}, "encoder": "h264_nvenc", "quality": 1.0,
            "container": "mp4", "audio_tracks": ["game", "mic"], "out_device": null, "mic_device": "{0.0.1.00000000}.{b2c1}", "game_volume": 1.0,
            "mic_volume": 0.8, "mic_muted": false, "key_clip": "Alt+KeyX", "key_rec": "Alt+KeyR", "key_bar": "Alt+KeyZ",
            "out_dir": "C:\\Users\\Joueur\\Videos\\Clipper", "ffmpeg": "ffmpeg", "driver_branch": "game_ready", "encode_chip": "auto", "monitor": 0,
            "stretch": "off", "desktop_capture": true, "buffer_dir": "C:\\Users\\Joueur\\AppData\\Local\\Temp\\Clipper\\buf", "overlay_mode": "hotkey",
            "key_overlay": "Alt+KeyF", "overlay_items": ["fps", "frametime", "cpu", "gpu"], "intro": false},
        "encoders": ["h264_nvenc", "hevc_nvenc", "av1_nvenc", "h264_amf", "hevc_amf", "libx264"], "native": [1920, 1200], "ffmpeg_ok": true,
        "gpus": [{"id": "nvidia", "name": "NVIDIA GeForce RTX 4060 Laptop GPU"}, {"id": "amd", "name": "AMD Radeon(TM) 780M"}],
        "monitors": [{"idx": 0, "w": 1920, "h": 1200, "name": "Écran 1 (interne)"}, {"idx": 1, "w": 1920, "h": 1080, "name": "Écran 2"}],
        "outputs": [{"id": "a1", "name": "Haut-parleurs (Realtek(R) Audio)"}, {"id": "a2", "name": "Casque (HyperX Cloud III S)"}],
        "inputs": [{"id": "{0.0.1.00000000}.{b2c1}", "name": "Micro (HyperX Cloud III S)"}, {"id": "b2", "name": "Réseau de micros (Realtek(R) Audio)"}],
        "hotkeys": {"clip": "Alt+X", "rec": "Ctrl+Alt+R", "bar": "Alt+Maj+Z", "overlay": "Alt+F"}, "hotkey_conflicts": ["Alt+R", "Alt+Z"],
        "recording": false, "rec_secs": 0, "gpu": {"name": "NVIDIA GeForce RTX 4060 Laptop GPU", "driver": "621.01"},
        "elevated": false, "gpu_scale": true, "cpu_temp": true, "autostart": false})
}

fn shot(f: &mut Front, name: &str, w: u32, h: u32, scale: f32, input: &Input) {
    let Ok(dir) = std::env::var("CLIPPER_SHOTS") else { return };
    let mut c = Canvas::new(w, h, scale);
    let mut st = UiState::default();
    let mut best = f64::MAX;
    for _ in 0..6 {
        let t = std::time::Instant::now();
        let mut ui = Ui { c: &mut c, i: input, s: &mut st, now: std::time::Instant::now() };
        f.frame(&mut ui);
        best = best.min(t.elapsed().as_secs_f64() * 1000.0);
    }
    println!("dessin {name} {w}x{h} : {best:.2} ms");
    f.out.clear();
    let raw = std::path::Path::new(&dir).join(format!("{name}.bgra"));
    std::fs::write(&raw, c.pm.data()).unwrap();
    let ok = std::process::Command::new("ffmpeg")
        .args(["-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "bgra", "-s", &format!("{w}x{h}"), "-i"])
        .arg(&raw)
        .arg(std::path::Path::new(&dir).join(format!("{name}.png")))
        .status()
        .is_ok_and(|s| s.success());
    let _ = std::fs::remove_file(raw);
    assert!(ok, "image {name} non écrite");
}

/// Fenêtre ouverte, souris immobile, rien en cours : après les animations d'ouverture, aucun onglet ne
/// demande de redessin (ni animation, ni réveil avant 1 s). Sinon Clipper redessine pour rien et use le
/// processeur pendant que la fenêtre reste ouverte.
#[test]
fn idle_tabs_do_not_redraw() {
    let mut f = Front::new(&demo(), Arc::new(|| {}));
    f.admin_note_closed = true;
    f.on(&Event::Videos(vec![]));
    let none = Input { mouse: (-1.0, -1.0), ..Default::default() };
    let mut c = Canvas::new(1110, 690, 1.0);
    let mut busy = vec![];
    // Apparence par défaut sur tous les onglets, les autres sur leurs pages propres (accueil, vidéos, réglages).
    let all = [Tab::Home, Tab::Clip, Tab::Stats, Tab::Videos, Tab::Drivers, Tab::Tools, Tab::Advanced, Tab::Look];
    let runs = all.iter().map(|t| ("v4", *t)).chain(crate::front::THEMES[1..].iter().flat_map(|(th, _)| [Tab::Home, Tab::Videos, Tab::Look].map(|t| (*th, t))));
    for (theme, tab) in runs {
        f.cfg.theme = theme.into();
        f.select_tab(tab);
        let mut st = UiState::default();
        let t0 = std::time::Instant::now();
        let mut last = (true, None);
        // Les animations d'ouverture durent moins d'une seconde.
        while t0.elapsed() < std::time::Duration::from_millis(1500) {
            let mut ui = Ui { c: &mut c, i: &none, s: &mut st, now: std::time::Instant::now() };
            f.frame(&mut ui);
            f.out.clear();
            last = (st.animating, f.next);
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        if last.0 || last.1.is_some_and(|d| d < std::time::Duration::from_secs(1)) {
            busy.push(format!("{theme} {tab:?} : animation {} , réveil {:?}", last.0, last.1));
        }
    }
    assert!(busy.is_empty(), "redessins sans raison : {busy:?}");
}

#[test]
#[ignore = "écrit des images dans CLIPPER_SHOTS"]
fn every_tab() {
    let mut f = Front::new(&demo(), Arc::new(|| {}));
    f.free.insert(f.cfg.out_dir.clone(), 212 * 1_073_741_824);
    f.free.insert(f.cfg.buffer_dir.clone(), 58 * 1_073_741_824);
    let none = Input { mouse: (-1.0, -1.0), ..Default::default() };
    let open = std::env::var("CLIPPER_OPEN").is_ok();
    if open {
        for k in ["clip:cap", "clip:q", "clip:k", "clip:l", "clip:s", "clip:ui", "clip:adv", "adv:chip", "adv:str", "adv:lim", "aud:a", "aud:g", "aud:m", "tools:clean"] {
            f.folds.insert(k.into(), true);
        }
    } else {
        f.folds.clear();
    }
    let tall = if open { 3300 } else { 690 };
    f.tab = Tab::Clip;
    shot(&mut f, "clip", 1110, tall, 1.0, &none);
    f.subs.insert("clip".into(), "clip:l".into());
    shot(&mut f, "clip-places", 1110, 690, 1.0, &none);
    f.cfg.buffer_ram = true;
    f.cfg.theme = "og".into();
    shot(&mut f, "clip-places-og", 1050, 600, 1.0, &none);
    (f.cfg.buffer_ram, f.cfg.theme) = (false, "v4".into());
    f.subs.clear();
    f.tab = Tab::Stats;
    shot(&mut f, "stats", 1110, if open { 1500 } else { 1250 }, 1.0, &none);
    f.cfg.overlay_graphs = vec!["fps".into()];
    shot(&mut f, "stats-125", 1388, 825, 1.25, &none);
    f.tab = Tab::Advanced;
    shot(&mut f, "advanced", 1110, if open { 1500 } else { 900 }, 1.0, &none);
    // Taille minimale de la fenêtre, 125 % : barre latérale et onglet, rien ne se chevauche.
    shot(&mut f, "advanced-min", 1313, 750, 1.25, &none);
    // Nouvelle version : page imposée, à la taille minimale et en grand, puis avec un échec réseau.
    f.update = Some("1.3.0".into());
    shot(&mut f, "update-min", 1313, 700, 1.25, &none);
    f.upd_err = Some("Download failed. Check your connection and try again.".into());
    shot(&mut f, "update-err", 1280, 800, 1.0, &none);
    f.upd_notes = Some(std::fs::read_to_string("installer/notes-test.md").unwrap_or_else(|_| "## New look\n- **Six themes** in Settings › Advanced › Appearance, including the **OG** orange and green.\n- Frozen clips after a resolution change are fixed.\n\n## Faster\n- Less RAM, smoother capture.\n".repeat(4)));
    shot(&mut f, "update-notes", 1050, 600, 1.0, &none);
    f.cfg.theme = "og".into();
    shot(&mut f, "update-og", 1050, 600, 1.0, &none);
    (f.cfg.theme, f.upd_notes) = ("v4".into(), None);
    (f.update, f.upd_err) = (None, None);
    f.tab = Tab::Audio;
    f.levels = (0.55, 0.3);
    shot(&mut f, "audio", 1110, if open { 1100 } else { 690 }, 1.0, &none);
    shot(&mut f, "audio-min", 1050, 600, 1.0, &none);
    f.tab = Tab::Videos;
    let items: Vec<Video> = (0..7u64)
        .map(|i| Video {
            path: format!("C:\\Users\\Joueur\\Videos\\Clipper\\Clip 2026-11-0{} 21-14-03.mp4", i + 1).into(),
            name: format!("Clip 2026-11-0{} 21-14-03.mp4", i + 1),
            thumb: format!("Clip 2026-11-0{} 21-14-03", i + 1),
            rec: i == 2,
            bytes: 152_000_000 * (i + 1),
            secs: 61.0 * (i as f64 + 1.0),
            date: 1_794_000_000 + i * 86_400,
            video: false,
            audio: 1,
        })
        .collect();
    f.on(&Event::Videos(items));
    shot(&mut f, "videos", 1110, 690, 1.0, &none);
    // Taille minimale (1050x600) et 125 % : rien sous le dock, rien qui se chevauche.
    shot(&mut f, "videos-min", 1050, 600, 1.0, &none);
    shot(&mut f, "videos-125", 1313, 750, 1.25, &none);
    // Accueil, avec les vidéos ci-dessus et le bandeau « pas en administrateur ».
    f.tab = Tab::Home;
    shot(&mut f, "home", 1110, 690, 1.0, &none);
    shot(&mut f, "home-min", 1313, 750, 1.25, &none);
    f.cfg.clipping = false;
    f.admin_note_closed = true;
    shot(&mut f, "home-off", 1110, 690, 1.0, &none);
    f.cfg.clipping = true;
    // Taille minimale : REC en cours (pilule de droite la plus large), confirmation de suppression, liste vide.
    f.recording = true;
    shot(&mut f, "home-rec", 1050, 600, 1.0, &none);
    f.recording = false;
    f.v_sel = f.vids.as_ref().and_then(|l| l.first()).map(|v| v.path.clone());
    f.del_box = true;
    shot(&mut f, "home-del", 1050, 600, 1.0, &none);
    f.del_box = false;
    f.home_play = true;
    shot(&mut f, "home-play", 1050, 600, 1.0, &none);
    f.home_play = false;
    let keep = f.vids.take();
    f.vids = Some(vec![]);
    shot(&mut f, "home-empty", 1050, 600, 1.0, &none);
    f.vids = keep;
    f.tab = Tab::Drivers;
    f.on(&Event::Driver { status: "update".into(), installed: "621.01".into(), latest: "626.14".into(), error: String::new() });
    shot(&mut f, "drivers", 1110, 690, 1.0, &none);
    f.tab = Tab::Home;
    shot(&mut f, "home-drv", 1050, 600, 1.0, &none);
    shot(&mut f, "home-wide", 1600, 900, 1.0, &none);
    f.tab = Tab::Tools;
    f.on(&Event::Clean(vec![
        CleanScan { id: "temp".into(), name: "Fichiers temporaires".into(), bytes: 1_840_000_000, files: 4213, admin: false, default: true, warn: String::new() },
        CleanScan { id: "wu".into(), name: "Cache de Windows Update".into(), bytes: 3_200_000_000, files: 812, admin: true, default: false, warn: "Windows retéléchargera les mises à jour en attente.".into() },
    ]));
    f.on(&Event::Ram { before: 4_100_000_000, after: 9_600_000_000, total: 16_000_000_000 });
    f.on(&Event::Toast { kind: Toast::Clip, text: "Clip enregistré · 3 min 00 s".into(), path: Some(r"C:\Users\Joueur\Videos\Clipper\Clip.mp4".into()) });
    shot(&mut f, "tools", 1110, 690, 1.0, &none);
    // Mise à l'échelle 150 % : mêmes proportions, texte net.
    f.tab = Tab::Clip;
    f.toasts.clear();
    shot(&mut f, "clip-150", 1665, 990, 1.5, &none);
}

#[test]
#[ignore = "écrit des images dans CLIPPER_SHOTS"]
fn bar() {
    let Ok(dir) = std::env::var("CLIPPER_SHOTS") else { return };
    let cfg: crate::config::Config = serde_json::from_value(demo()["config"].clone()).unwrap();
    let mut b = crate::barui::BarUi::new(&cfg, Arc::new(|| {}));
    let keys = serde_json::from_value(demo()["hotkeys"].clone()).unwrap_or_default();
    b.on(&Event::Show { config: Box::new(cfg.clone()), keys, native: (1920, 1200), overlay_on: true, recording: false, rec_secs: 0 });
    let clip = |p: &str, name: &str, secs: f64| Video { path: p.into(), name: name.into(), thumb: name.trim_end_matches(".mp4").into(), rec: false, bytes: 0, secs, date: 0, video: true, audio: 1 };
    b.on(&Event::Recent(vec![clip(r"C:\a\Clip 1.mp4", "Clip 2026-11-07 21-14-03.mp4", 180.0), clip(r"C:\a\Clip 2.mp4", "Clip 2026-11-06 20-02-41.mp4", 61.0)]));
    b.on(&Event::Toast { kind: Toast::Clip, text: "Clip enregistré · 3 min 00 s".into(), path: Some(r"C:\a\Clip 1.mp4".into()) });
    std::thread::sleep(std::time::Duration::from_millis(400)); // animation d'entrée terminée
    let (w, h) = (1040u32, 420u32);
    let mut c = Canvas::new(w, h, 1.0);
    let mut st = UiState::default();
    let input = Input { mouse: (-1.0, -1.0), ..Default::default() };
    let mut ui = Ui { c: &mut c, i: &input, s: &mut st, now: std::time::Instant::now() };
    b.frame(&mut ui);
    // Fond gris moyen sous la transparence, pour voir les bords.
    let mut px = c.pm.data().to_vec();
    for p in px.chunks_exact_mut(4) {
        let a = p[3] as u32;
        for ch in &mut p[..3] {
            *ch = (*ch as u32 + 96 * (255 - a) / 255).min(255) as u8;
        }
        p[3] = 255;
    }
    let raw = std::path::Path::new(&dir).join("bar.bgra");
    std::fs::write(&raw, px).unwrap();
    let ok = std::process::Command::new("ffmpeg").args(["-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "bgra", "-s", &format!("{w}x{h}"), "-i"]).arg(&raw).arg(std::path::Path::new(&dir).join("bar.png")).status().is_ok_and(|s| s.success());
    let _ = std::fs::remove_file(raw);
    assert!(ok);
}

/// Le lecteur reçoit-il les images au rythme du clip ? Lit 4 s d'un vrai fichier (CLIPPER_CLIP) et compte.
/// Son prêt 1,5 s après l'image : il doit être recalé (journal « son prêt … recalé »), pas joué en retard.
#[test]
#[ignore = "lit un vrai clip avec ffmpeg"]
fn player_late_audio() {
    use std::sync::atomic::Ordering::Relaxed;
    let Ok(clip) = std::env::var("CLIPPER_CLIP") else { return };
    let log = crate::config::dir().join("log.txt");
    let before = std::fs::read_to_string(&log).unwrap_or_default().len();
    crate::player::AUDIO_DELAY_MS.store(1500, Relaxed); // après la 1re image, même avec cuda (~0,9 s)
    let mut p = crate::player::Player::new("ffmpeg", Arc::new(|| {}));
    p.set_size(384.0, 216.0);
    p.open_playing(std::path::Path::new(&clip), 48.0, 3);
    let t = std::time::Instant::now();
    while t.elapsed() < std::time::Duration::from_millis(3000) {
        p.tick();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    p.close();
    crate::player::AUDIO_DELAY_MS.store(0, Relaxed);
    let all = std::fs::read_to_string(&log).unwrap_or_default();
    let new = &all[before.min(all.len())..];
    println!("{}", new.lines().filter(|l| l.contains("son prêt")).collect::<Vec<_>>().join("\n"));
    assert!(new.contains("son prêt"), "son en retard non recalé");
}

#[test]
#[ignore = "lit un vrai clip avec ffmpeg"]
fn player_rate() {
    let Ok(clip) = std::env::var("CLIPPER_CLIP") else { return };
    let n = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let n2 = n.clone();
    let mut p = crate::player::Player::new("ffmpeg", Arc::new(move || { n2.fetch_add(1, std::sync::atomic::Ordering::Relaxed); }));
    p.set_size(594.0, 334.0);
    p.open(std::path::Path::new(&clip), 60.0, 1);
    std::thread::sleep(std::time::Duration::from_millis(1500));
    println!("image fixe reçue : {}", p.has_frame());
    n.store(0, std::sync::atomic::Ordering::Relaxed);
    p.toggle();
    let mut last = 0;
    for s in 1..=4 {
        std::thread::sleep(std::time::Duration::from_secs(1));
        let c = n.load(std::sync::atomic::Ordering::Relaxed);
        println!("seconde {s} : {} images, position {:.1} s", c - last, p.pos());
        last = c;
    }
    p.close();
}

/// Délais du lecteur sur un vrai clip (CLIPPER_CLIP) : clic sur un clip -> 1re image, lecture -> mouvement,
/// saut pendant la lecture, saut à l'arrêt, glissement sur la barre (images vues pendant le geste).
/// `tick` est appelé toutes les 2 ms, comme le ferait l'interface.
#[test]
#[ignore = "lit un vrai clip avec ffmpeg"]
fn player_latency() {
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    use std::time::{Duration, Instant};
    let Ok(clip) = std::env::var("CLIPPER_CLIP") else { return };
    let n = Arc::new(AtomicU32::new(0));
    let n2 = n.clone();
    let mut p = crate::player::Player::new("ffmpeg", Arc::new(move || { n2.fetch_add(1, Relaxed); }));
    let (w, h) = std::env::var("CLIPPER_SIZE").ok().and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()))).unwrap_or((384.0, 216.0));
    p.set_size(w, h);
    let wait = |p: &mut crate::player::Player, ok: &dyn Fn(&crate::player::Player, u32) -> bool| -> u128 {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(5) {
            p.tick();
            if ok(p, n.load(Relaxed)) {
                return t.elapsed().as_millis();
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        9999
    };
    for round in 0..3 {
        // Clic sur un clip de la barre : lecture directe, sans image fixe.
        p.open_playing(std::path::Path::new(&clip), 48.0, 3);
        let direct = wait(&mut p, &|p, _| p.pos() > 0.001);
        println!("tour {round} : clic dans la barre, mouvement après {direct} ms");
        p.close();
        p.open(std::path::Path::new(&clip), 48.0, 3);
        let n0 = n.load(Relaxed);
        let first = wait(&mut p, &|_, c| c > n0);
        p.toggle();
        let play = wait(&mut p, &|p, _| p.pos() > 0.001);
        std::thread::sleep(Duration::from_millis(500));
        p.seek(20.0);
        let n1 = n.load(Relaxed);
        let seek_img = wait(&mut p, &|_, c| c > n1);
        let seek_play = wait(&mut p, &|p, _| p.pos() > 20.001);
        std::thread::sleep(Duration::from_millis(300));
        p.pause();
        std::thread::sleep(Duration::from_millis(100));
        let n2 = n.load(Relaxed);
        p.seek(30.0);
        let seek_paused = wait(&mut p, &|_, c| c > n2);
        // Glissement de 5 s à 35 s en 1 s (une position toutes les 16 ms), puis lâcher en lecture.
        p.toggle();
        std::thread::sleep(Duration::from_millis(400));
        let n3 = n.load(Relaxed);
        let t = Instant::now();
        let mut i = 0;
        while t.elapsed() < Duration::from_secs(1) {
            p.scrub(5.0 + 30.0 * t.elapsed().as_secs_f64());
            p.tick();
            i += 1;
            std::thread::sleep(Duration::from_millis(16));
        }
        let seen = n.load(Relaxed) - n3;
        p.scrub_end();
        let end = p.pos();
        let release = wait(&mut p, &|p, _| p.pos() > end + 0.001);
        println!("tour {round} : 1re image {first} ms, lecture {play} ms, saut en lecture : image {seek_img} ms puis mouvement {seek_play} ms, saut à l'arrêt {seek_paused} ms, glissement : {seen} images sur {i} positions, reprise au lâcher {release} ms");
        p.close();
    }
}

/// Lecture de 5 s au rythme réel (taille CLIPPER_SIZE, ex. 384x216) : le processeur des ffmpeg est relevé
/// à côté (scratchpad/cpu.ps1).
#[test]
#[ignore = "lit un vrai clip avec ffmpeg"]
fn player_cpu() {
    use std::time::{Duration, Instant};
    let Ok(clip) = std::env::var("CLIPPER_CLIP") else { return };
    let (w, h) = std::env::var("CLIPPER_SIZE").ok().and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()))).unwrap_or((384.0, 216.0));
    let mut p = crate::player::Player::new("ffmpeg", Arc::new(|| {}));
    p.set_size(w, h);
    p.open(std::path::Path::new(&clip), 48.0, 3);
    std::thread::sleep(Duration::from_millis(300));
    p.toggle();
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(5) {
        p.tick();
        std::thread::sleep(Duration::from_millis(16));
    }
    println!("position {:.2} s", p.pos());
    std::thread::sleep(Duration::from_millis(300)); // relevé final avant l'arrêt
    p.close();
}

/// Temps passé dans le fil de la fenêtre par chaque geste du lecteur (CLIPPER_CLIP) : ouvrir, lire, sauter,
/// mettre en pause. Tout ce qui dépasse quelques ms se voit comme une saccade de l'interface.
#[test]
#[ignore = "lit un vrai clip avec ffmpeg"]
fn player_ui_block() {
    use std::time::{Duration, Instant};
    let Ok(clip) = std::env::var("CLIPPER_CLIP") else { return };
    let mut p = crate::player::Player::new("ffmpeg", Arc::new(|| {}));
    p.set_size(1152.0, 648.0);
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    for round in 0..3 {
        let t = Instant::now();
        p.open(std::path::Path::new(&clip), 48.0, 3);
        let open = ms(t);
        std::thread::sleep(Duration::from_millis(300));
        let t = Instant::now();
        p.toggle();
        p.tick();
        let play = ms(t);
        std::thread::sleep(Duration::from_millis(600));
        let t = Instant::now();
        p.seek(20.0);
        p.tick();
        let seek = ms(t);
        std::thread::sleep(Duration::from_millis(200));
        let t = Instant::now();
        p.tick();
        let respawn = ms(t);
        std::thread::sleep(Duration::from_millis(600));
        let t = Instant::now();
        p.pause();
        let pause = ms(t);
        let t = Instant::now();
        p.close();
        let close = ms(t);
        println!("tour {round} : ouvrir {open:.1} ms, lire {play:.1} ms, sauter {seek:.1} ms, relance {respawn:.1} ms, pause {pause:.1} ms, fermer {close:.1} ms");
    }
}

/// Commandes typées (cmd.rs) envoyées par la fenêtre, sans fenêtre ni ffmpeg : onglet Vidéos, réglages.
#[test]
fn front_sends_typed_commands() {
    use crate::cmd::Cmd;
    let mut f = Front::new(&demo(), Arc::new(|| {}));
    f.out.clear();
    f.select_tab(Tab::Videos);
    assert_eq!(f.out, vec![Cmd::Videos]);
    f.out.clear();
    f.set("clip.fps", json!(30));
    f.flush();
    let mut want = serde_json::Map::new();
    want.insert("clip.fps".into(), json!(30));
    assert_eq!(f.out, vec![Cmd::SetMany(want)]);
}

/// Supprimer ou renommer un clip juste après avoir fermé le lecteur (CLIPPER_CLIP copié à part) : ffmpeg,
/// arrêté sans attendre sa fin, ne doit plus tenir le fichier.
#[test]
#[ignore = "lit un vrai clip avec ffmpeg"]
fn player_close_releases_file() {
    use std::time::Duration;
    let Ok(clip) = std::env::var("CLIPPER_CLIP") else { return };
    let dir = std::env::temp_dir().join("clipper-close-test");
    let _ = std::fs::create_dir_all(&dir);
    for (round, rename) in [(0, false), (1, true), (2, false)] {
        let f = dir.join(format!("c{round}.mp4"));
        std::fs::copy(&clip, &f).unwrap();
        let mut p = crate::player::Player::new("ffmpeg", Arc::new(|| {}));
        p.set_size(1152.0, 648.0);
        p.open(&f, 48.0, 3);
        std::thread::sleep(Duration::from_millis(300));
        p.toggle();
        p.tick();
        std::thread::sleep(Duration::from_millis(500));
        p.close();
        let r = if rename { std::fs::rename(&f, dir.join(format!("r{round}.mp4"))) } else { std::fs::remove_file(&f) };
        println!("tour {round} : {} juste après close : {r:?}", if rename { "renommer" } else { "supprimer" });
        assert!(r.is_ok());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Fichier sans image (abîmé) : la lecture s'arrête sur place, elle ne saute pas à la fin comme un clip fini.
#[test]
#[ignore = "lance ffmpeg"]
fn player_stops_in_place_when_no_frame_decodes() {
    let f = std::env::temp_dir().join("clipper-broken-clip.mp4");
    std::fs::write(&f, b"pas une video").unwrap();
    let mut p = crate::player::Player::new("ffmpeg", Arc::new(|| {}));
    p.set_size(384.0, 216.0);
    p.open_playing(&f, 30.0, 1);
    let t = std::time::Instant::now();
    while t.elapsed() < std::time::Duration::from_secs(3) {
        p.tick();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(p.pos() < 1.0, "position {} : le lecteur a sauté à la fin", p.pos());
    p.close();
    let _ = std::fs::remove_file(&f);
}

/// Exemple de vidéos pour les rendus et les clics.
fn sample(n: u64) -> Vec<Video> {
    (0..n)
        .map(|i| Video { path: format!("C:/v/Clip 2026-11-0{} 21-14-03.mp4", i + 1).into(), name: format!("Clip 2026-11-0{} 21-14-03.mp4", i + 1), thumb: format!("Clip {i}"), rec: i == 2, bytes: 152_000_000 * (i + 1), secs: 61.0 * (i as f64 + 1.0), date: 1_794_000_000 + i * 86_400, video: false, audio: 1 })
        .collect()
}

/// Chaque apparence : un clic partout dans sa barre du haut et sa colonne de gauche, depuis l'accueil, doit
/// mener à chaque grand onglet (Vidéos, Clip, Outils, Avancé…). Vérifie que la navigation de chaque thème
/// reçoit bien ses clics (rien de dessiné par-dessus) à la taille minimale de la fenêtre.
#[test]
#[ignore = "long (3 min) : clique partout dans chaque thème"]
fn every_theme_reaches_every_tab() {
    let (w, h) = (1050.0f32, 600.0f32);
    for (theme, _) in crate::front::THEMES {
        let mut f = Front::new(&demo(), Arc::new(|| {}));
        f.cfg.theme = theme.into();
        f.admin_note_closed = true;
        f.on(&Event::Videos(sample(3)));
        let mut c = Canvas::new(w as u32, h as u32, 1.0);
        let mut seen = std::collections::BTreeSet::new();
        // Barre du haut (sous-onglets compris) et colonne de gauche ; depuis l'accueil, puis depuis Clip et
        // Outils (sous-onglets de Réglages et d'Outils).
        let pts: Vec<(f32, f32)> = (0..(w as i32 / 13)).flat_map(|x| (0..10).map(move |y| (x as f32 * 13.0 + 5.0, y as f32 * 13.0 + 5.0)))
            .chain((0..17).flat_map(|x| (10..(h as i32 / 13)).map(move |y| (x as f32 * 13.0 + 5.0, y as f32 * 13.0 + 5.0))))
            .collect();
        for (from, at) in [Tab::Home, Tab::Clip, Tab::Tools].into_iter().flat_map(|t| pts.iter().map(move |p| (t, *p))) {
            let mut st = UiState::default();
            f.tab = from;
            for i in [Input { mouse: at, ..Default::default() }, Input { mouse: at, down: true, pressed: true, ..Default::default() }, Input { mouse: at, released: true, ..Default::default() }] {
                let mut ui = Ui { c: &mut c, i: &i, s: &mut st, now: std::time::Instant::now() };
                f.frame(&mut ui);
                ui.end();
            }
            f.out.clear();
            (f.closing, f.fullscreen, f.home_play) = (None, false, false);
            seen.insert(format!("{:?}", f.tab));
        }
        for want in ["Videos", "Clip", "Audio", "Tools", "Drivers", "Stats", "Advanced", "Look"] {
            assert!(seen.contains(want), "thème {theme} : {want} inaccessible (atteints : {seen:?})");
        }
        println!("thème {theme} : {seen:?}");
    }
}

/// Onglet Apparence : depuis chaque thème, un clic sur les cartes mène à chacun des six.
#[test]
fn every_theme_can_switch_to_every_theme() {
    let mut c = Canvas::new(1110, 690, 1.0);
    for (from, _) in crate::front::THEMES {
        let mut reached = std::collections::BTreeSet::new();
        for at in (0..18).flat_map(|x| (2..11).map(move |y| (x as f32 * 60.0 + 30.0, y as f32 * 60.0 + 30.0))) {
            let mut f = Front::new(&demo(), Arc::new(|| {}));
            (f.cfg.theme, f.admin_note_closed) = (from.into(), true);
            f.select_tab(Tab::Look);
            let mut st = UiState::default();
            for i in [Input { mouse: at, ..Default::default() }, Input { mouse: at, down: true, pressed: true, ..Default::default() }, Input { mouse: at, released: true, ..Default::default() }] {
                let mut ui = Ui { c: &mut c, i: &i, s: &mut st, now: std::time::Instant::now() };
                f.frame(&mut ui);
                ui.end();
            }
            reached.insert(f.cfg.theme.clone());
        }
        assert_eq!(reached.len(), crate::front::THEMES.len(), "depuis {from} : {reached:?}");
    }
}

/// Rendus de chaque apparence (onglets principaux, taille minimale, 125 %, REC, notification).
#[test]
#[ignore = "écrit des images dans CLIPPER_SHOTS"]
fn every_theme() {
    let none = Input { mouse: (-1.0, -1.0), ..Default::default() };
    for (theme, _) in crate::front::THEMES {
        let mut f = Front::new(&demo(), Arc::new(|| {}));
        f.cfg.theme = theme.into();
        f.on(&Event::Videos(sample(7)));
        f.on(&Event::Driver { status: "update".into(), installed: "621.01".into(), latest: "626.14".into(), error: String::new() });
        for (tab, name) in [(Tab::Home, "home"), (Tab::Videos, "videos"), (Tab::Clip, "clip"), (Tab::Audio, "audio"), (Tab::Tools, "tools"), (Tab::Advanced, "advanced"), (Tab::Drivers, "drivers"), (Tab::Stats, "stats"), (Tab::Look, "look")] {
            f.tab = tab;
            shot(&mut f, &format!("{theme}-{name}"), 1110, 690, 1.0, &none);
        }
        f.tab = Tab::Home;
        f.recording = true;
        f.on(&Event::Toast { kind: Toast::Clip, text: "Clip enregistré · 3 min 00 s".into(), path: Some(r"C:\v\Clip.mp4".into()) });
        shot(&mut f, &format!("{theme}-home-min-rec"), 1050, 600, 1.0, &none);
        f.recording = false;
        f.toasts.clear();
        f.tab = Tab::Videos;
        shot(&mut f, &format!("{theme}-videos-125"), 1313, 750, 1.25, &none);
        f.tab = Tab::Advanced;
        shot(&mut f, &format!("{theme}-advanced-min"), 1050, 600, 1.0, &none);
        f.tab = Tab::Look;
        shot(&mut f, &format!("{theme}-look-min"), 1050, 600, 1.0, &none);
    }
}

/// Navigation en pilule flottante (calque) : un clic sur « Vidéos » change bien d'onglet, et le contenu
/// dessous (l'image de l'accueil, cliquable) ne reçoit pas ce clic.
#[test]
fn dock_click_changes_tab() {
    let vids = || -> Vec<Video> {
        (0..3u64)
            .map(|i| Video { path: format!("C:/v/Clip {i}.mp4").into(), name: format!("Clip {i}.mp4"), thumb: format!("Clip {i}"), rec: false, bytes: 1, secs: 60.0, date: 1_794_000_000, video: false, audio: 1 })
            .collect()
    };
    for (from, w, h) in [(Tab::Tools, 1110.0f32, 690.0f32), (Tab::Home, 1110.0, 690.0), (Tab::Home, 1050.0, 600.0)] {
        let mut f = Front::new(&demo(), Arc::new(|| {}));
        f.on(&Event::Videos(vids()));
        f.tab = from;
        let mut c = Canvas::new(w as u32, h as u32, 1.0);
        let mut st = UiState::default();
        // Case « Vidéos » de la pilule de navigation, là où elle est dessinée.
        let cell = f.nav_cells(w).1[1];
        let at = (cell.cx(), cell.cy());
        for i in [Input { mouse: at, ..Default::default() }, Input { mouse: at, down: true, pressed: true, ..Default::default() }, Input { mouse: at, released: true, ..Default::default() }] {
            let mut ui = Ui { c: &mut c, i: &i, s: &mut st, now: std::time::Instant::now() };
            f.frame(&mut ui);
            ui.end();
        }
        assert_eq!(f.tab, Tab::Videos, "depuis {from:?} en {w}x{h}");
        assert!(!f.home_play, "l'image de l'accueil a reçu le clic");
    }
}

/// Accueil : la pilule « pilote disponible » posée sur l'image ouvre Pilotes, et l'image dessous ne lance
/// pas la lecture.
#[test]
fn home_driver_pill_opens_drivers() {
    let mut f = Front::new(&demo(), Arc::new(|| {}));
    f.admin_note_closed = true;
    f.on(&Event::Videos(vec![Video { path: "C:/v/Clip 0.mp4".into(), name: "Clip 0.mp4".into(), thumb: "Clip 0".into(), rec: false, bytes: 1, secs: 60.0, date: 1_794_000_000, video: true, audio: 1 }]));
    f.on(&Event::Driver { status: "update".into(), installed: "621.01".into(), latest: "626.14".into(), error: String::new() });
    f.tab = Tab::Home;
    let (w, h) = (1050u32, 600u32);
    let mut c = Canvas::new(w, h, 1.0);
    let mut st = UiState::default();
    // Bout droit de la pilule, collée à la marge droite sous les pilules du haut.
    let at = (w as f32 - crate::front_home::EDGE - 20.0, crate::front_home::TOP_H + 17.0);
    for i in [Input { mouse: at, ..Default::default() }, Input { mouse: at, down: true, pressed: true, ..Default::default() }, Input { mouse: at, released: true, ..Default::default() }] {
        let mut ui = Ui { c: &mut c, i: &i, s: &mut st, now: std::time::Instant::now() };
        f.frame(&mut ui);
        ui.end();
    }
    assert_eq!(f.tab, Tab::Drivers);
    assert!(!f.home_play, "l'image de l'accueil a reçu le clic");
}
