//! Fenêtre principale, dessinée nativement (plus de page web). L'état ci-dessous remplace les variables de
//! l'ancienne page ; les échanges avec le reste de Clipper gardent le même format : commandes JSON vers
//! `App::ipc` (file `out`) et messages JSON reçus par `on` (les anciens `window.__on`).
use crate::cmd::{Cmd, VideoAct};
use crate::config::Config;
use crate::event::{DriverStep, Event, Toast as ToastKind};
use crate::gfx::{Canvas, Col, F, R, hex, md, pal, r, text_w};
use crate::player::Player;
use crate::widgets::{Btn, Ui, ease, id, idn};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab {
    /// Accueil : ce que fait Clipper, les raccourcis, les derniers clips (front_home.rs).
    Home,
    Clip,
    Audio,
    Videos,
    Drivers,
    Tools,
    /// Statistiques à l'écran (overlay en jeu).
    Stats,
    /// Démarrage, administrateur, puce d'encodage, mode étiré, limites connues.
    Advanced,
    /// Choix de la mise en page (front_look.rs).
    Look,
}

impl Tab {
    pub fn name(self) -> &'static str {
        match self {
            Tab::Home => "home",
            Tab::Clip => "clip",
            Tab::Audio => "audio",
            Tab::Videos => "videos",
            Tab::Drivers => "drivers",
            Tab::Tools => "tools",
            Tab::Stats => "stats",
            Tab::Advanced => "advanced",
            Tab::Look => "look",
        }
    }
    pub fn parse(s: &str) -> Option<Tab> {
        [Tab::Home, Tab::Clip, Tab::Audio, Tab::Stats, Tab::Videos, Tab::Drivers, Tab::Tools, Tab::Advanced, Tab::Look].into_iter().find(|t| t.name() == s)
    }
}

pub struct Vid {
    pub path: PathBuf,
    pub name: String,
    pub stem: String,
    pub rec: bool,
    pub bytes: u64,
    pub secs: f64,
    pub date: u64,
    pub audio: usize,
    pub video: bool,
}

pub struct Toast {
    pub kind: String,
    pub text: String,
    pub path: Option<PathBuf>,
    pub t0: Instant,
    pub out: Option<Instant>,
}

#[derive(Default)]
pub struct Drv {
    pub asked: bool,
    /// "", "ok", "update", "error"
    pub status: String,
    pub installed: String,
    pub latest: String,
    pub error: String,
    pub confirm: bool,
    /// "" (rien), "download", "verify", "install", "done"
    pub phase: String,
    pub done: u64,
    pub total: u64,
    pub prog_err: String,
}

pub struct CleanItem {
    pub id: String,
    pub name: String,
    pub bytes: u64,
    pub files: u64,
    pub admin: bool,
    pub warn: String,
    pub on: bool,
}

#[derive(Default)]
pub struct Tools {
    pub scanning: bool,
    pub items: Option<Vec<CleanItem>>,
    pub confirm: bool,
    pub running: bool,
    pub done: Option<String>,
    pub ram_wait: bool,
    pub ram: Option<(u64, u64, u64)>,
}

use crate::config::LIVE;

/// Apparences proposées (réglage « theme ») : (clé, nom affiché). Mises en page : front_home.rs (v4) et
/// front_theme*.rs ; couleurs OG : gfx::OG_MAP.
pub const THEMES: [(&str, &str); 6] = [("v4", "Plein écran"), ("v1", "Barre latérale"), ("v2", "Onglets"), ("v3", "Rail d'icônes"), ("v5", "Clips d'abord"), ("og", "OG (orange et vert)")];

pub struct Front {
    pub cfg: Config,
    pub tab: Tab,
    pub out: Vec<Cmd>,
    // données fixes de l'ouverture
    pub encoders: Vec<String>,
    pub native: (u32, u32),
    pub monitors: Vec<(u32, String)>,
    pub outputs: Vec<(String, String)>,
    pub inputs: Vec<(String, String)>,
    pub gpus: Vec<(String, String)>,
    pub ffmpeg_ok: bool,
    pub ff_installing: bool,
    pub cpu_temp: bool,
    /// Cartes NVIDIA mesurables par l'overlay (NVML).
    pub gpu_names: Vec<String>,
    pub gpu_scale: Option<bool>,
    pub elevated: bool,
    pub autostart: bool,
    pub admin_busy: bool,
    /// Bandeau « pas en mode administrateur » fermé par sa croix : masqué jusqu'au prochain lancement.
    pub admin_note_closed: bool,
    // réglages
    pending: Map<String, Value>,
    flush_at: Option<Instant>,
    save_msg: Option<(String, String, Option<Instant>)>,
    pub folds: HashMap<String, bool>,
    /// Sous-onglet choisi dans chaque onglet (« clip » -> « clip:q »).
    pub subs: HashMap<String, String>,
    /// Curseur en cours de glissement et largeur de sa barre, figée jusqu'au relâchement.
    pub fader_hold: Option<(u64, f32)>,
    /// Sous-onglets de l'onglet affiché : (préfixe, clé choisie). None : onglet sans sous-onglets.
    pub sub_on: Option<(String, String)>,
    /// Dernière section ouverte par `grp` en mode sous-onglets : affichée ou non (lu par `grp_end`).
    grp_sub: Option<bool>,
    // raccourcis
    pub hk: [Option<String>; 6],
    pub conflicts: Vec<String>,
    pub hk_wait: Option<usize>,
    // barre de titre
    pub update: Option<String>,
    /// Notes de version ouvertes sur la page de mise à jour.
    pub upd_notes: Option<String>,
    pub upd_text: Option<String>,
    /// Installateur déjà téléchargé et vérifié en tâche de fond : le clic installe tout de suite.
    pub upd_ready: bool,
    /// Échec du dernier essai (réseau…), affiché dans l'encadré de la page de mise à jour.
    pub upd_err: Option<String>,
    pub recording: bool,
    pub rec_t0: Instant,
    // emplacements
    pub free: HashMap<PathBuf, u64>,
    // vidéos
    pub vids: Option<Vec<Vid>>,
    /// Liste des vidéos déjà demandée par l'accueil (une fois par ouverture).
    pub home_asked: bool,
    /// Dernier jeu clippé et son icône à la taille d'affichage (taille en pixels, relu après chaque clip).
    pub game: Option<(u32, Option<(String, Option<tiny_skia::Pixmap>)>)>,
    /// Marque-pages de la vidéo affichée, lus une fois par vidéo.
    pub marks: Option<(PathBuf, Vec<f64>)>,
    /// Un clip se lit dans le grand cadre de l'accueil (front_home.rs).
    pub home_play: bool,
    /// Apparence « Onglets » : cases des onglets de la barre du haut, relevées à chaque dessin (tests).
    pub nav_hit: Vec<(Tab, R)>,
    /// Apparence « Clips d'abord » : glissement en cours sur la bande de temps sous le lecteur.
    pub tl_scrub: bool,
    /// Fond de l'accueil : (clip, taille en pixels, image décodée à cette taille quand elle arrive).
    pub poster: Option<(PathBuf, (u32, u32), std::sync::Arc<std::sync::Mutex<Option<Vec<u8>>>>)>,
    /// Icônes des jeux par (dossier, taille en pixels), pour les miniatures (gameicon.rs).
    pub game_icons: HashMap<(String, u32), Option<tiny_skia::Pixmap>>,
    pub v_sel: Option<PathBuf>,
    /// Vidéos cochées (Ctrl+clic, Maj+clic, case, Ctrl+A) : supprimées d'un coup.
    pub v_multi: std::collections::HashSet<PathBuf>,
    pub v_pending: Option<PathBuf>,
    /// Dernier clip cliqué ou coché : point de départ d'un Maj+clic.
    pub v_anchor: Option<PathBuf>,
    pub ren: Option<String>,
    pub del_box: bool,
    pub del_ask: bool,
    pub thumbs: HashMap<String, Option<tiny_skia::Pixmap>>,
    pub player: Player,
    pub p_idle: Instant,
    pub p_mouse: (f32, f32),
    /// Glissement en cours sur la barre de temps du lecteur.
    pub p_scrub: bool,
    /// Aperçu au survol de la barre de temps.
    pub preview: crate::preview::Preview,
    pub fullscreen: bool,
    /// Fenêtre agrandie (bouton carré, F11, double-clic sur la barre de titre), relu à chaque dessin.
    pub maximized: bool,
    /// Bouton survolé et début du survol (info-bulle après 0,5 s), et bulle à dessiner par-dessus tout.
    tip: Option<(u64, Instant)>,
    tip_box: Option<(R, String)>,
    pub ctx: Option<(PathBuf, (f32, f32))>,
    // pilotes, outils
    pub gpu: Option<(String, String)>,
    pub drv: Drv,
    pub tools: Tools,
    // audio
    pub levels: (f32, f32),
    /// Vumètres : niveau affiché, pic tenu, instant du pic, dernier dessin (front_a.rs, `vu`).
    pub vu: std::collections::HashMap<u64, (f32, f32, Instant, Instant)>,
    levels_at: Instant,
    // calques
    pub toasts: Vec<Toast>,
    pub intro: Option<Instant>,
    /// Vidéo d'accueil d'une version personnalisée (« intro.mp4 » à côté de clipper.exe), pas encore vue ;
    /// vrai une fois la lecture lancée.
    pub film: Option<(PathBuf, bool)>,
    pub closing: Option<Instant>,
    /// Délai avant le prochain dessin utile (compteur REC, notification qui part, clignotement…).
    pub next: Option<Duration>,
    /// Réglages en JSON, faits une fois par image (avant : une conversion complète par contrôle affiché).
    cfg_json: Option<Value>,
    /// Miniatures encore décodables pendant cette image ; le reste attend l'image suivante (défilement fluide).
    thumb_left: u8,
    thumb_more: bool,
    /// Miniatures pas encore faites (créées en tâche de fond après le clip) : dernier essai et nombre d'essais.
    thumb_miss: HashMap<String, (Instant, u8)>,
    thumb_wait: bool,
}

pub const HK: [(&str, &str, &str); 6] = [
    ("clip", "key_clip", "Enregistrer un clip"), ("rec", "key_rec", "Démarrer / arrêter le REC"), ("bar", "key_bar", "Ouvrir la barre"),
    ("overlay", "key_overlay", "Afficher les statistiques"), ("clipping", "key_clipping", "Activer / désactiver le clipping"),
    ("mark", "key_mark", "Marquer un moment fort"),
];

/// « Alt+KeyX » -> « Alt+X ».
pub fn pretty(k: &str) -> String {
    let mut s = String::new();
    for part in k.split('+') {
        if !s.is_empty() {
            s.push('+');
        }
        let p = part.strip_prefix("Key").filter(|x| x.len() == 1).or_else(|| part.strip_prefix("Digit").filter(|x| x.len() == 1)).unwrap_or(part);
        s.push_str(match p {
            "Shift" => "Maj",
            "Control" => "Ctrl",
            x => x,
        });
    }
    s
}

pub fn fr(v: f64, d: usize) -> String {
    format!("{v:.d$}").replace('.', ",")
}

/// 12345678 -> « 12 345 678 » (espaces insécables fines, comme toLocaleString('fr-FR')).
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('\u{202f}');
        }
        out.push(ch);
    }
    out
}

pub fn bytes(b: u64) -> String {
    let b = b as f64;
    if b >= 1_073_741_824.0 {
        format!("{} Go", fr(b / 1_073_741_824.0, if b >= 1e11 { 0 } else { 1 }))
    } else if b >= 1_048_576.0 {
        format!("{} Mo", thousands((b / 1_048_576.0).round() as u64))
    } else {
        format!("{} ko", ((b / 1024.0).round() as u64).max(1))
    }
}

/// 75 -> « 1:15 », 3700 -> « 1:01:40 ».
pub fn dur(s: f64) -> String {
    let s = s.round().max(0.0) as u64;
    let (h, m, x) = (s / 3600, s % 3600 / 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{x:02}") } else { format!("{m}:{x:02}") }
}

/// Date d'un fichier : « 8 nov., 19:12 » (heure locale).
pub fn when(unix: u64) -> String {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let ticks = (unix + 11_644_473_600) * 10_000_000;
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut loc): (SYSTEMTIME, SYSTEMTIME) = unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
    unsafe {
        FileTimeToSystemTime(&ft, &mut utc);
        SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut loc);
    }
    const M: [&str; 12] = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];
    format!("{} {}, {:02}:{:02}", loc.wDay, M[(loc.wMonth as usize).clamp(1, 12) - 1], loc.wHour, loc.wMinute)
}

/// Écrit `val` au chemin « a.b » d'un objet JSON. Faux si le chemin n'existe pas.
fn set_path(v: &mut Value, key: &str, val: Value) -> bool {
    let mut slot = v;
    for part in key.split('.') {
        match slot.get_mut(part) {
            Some(s) => slot = s,
            None => return false,
        }
    }
    *slot = val;
    true
}

fn pairs(v: &Value, a: &str, b: &str) -> Vec<(String, String)> {
    v.as_array().into_iter().flatten().map(|x| (x[a].as_str().unwrap_or("").to_string(), x[b].as_str().unwrap_or("").to_string())).collect()
}

impl Front {
    /// `init` : le même objet que l'ancien `window.__INIT__`.
    pub fn new(init: &Value, wake: std::sync::Arc<dyn Fn() + Send + Sync>) -> Front {
        let cfg: Config = serde_json::from_value(init["config"].clone()).unwrap_or_default();
        let hk = |k: &str| init["hotkeys"][k].as_str().map(String::from);
        let folds = std::fs::read_to_string(crate::config::dir().join("ui.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let now = Instant::now();
        let mut player = Player::new(&cfg.ffmpeg, wake);
        // Volume du lecteur gardé d'une ouverture à l'autre.
        if let Some(v) = std::fs::read_to_string(crate::config::dir().join("volume.txt")).ok().and_then(|s| s.trim().parse::<f32>().ok()) {
            player.set_volume(v, v == 0.0);
        }
        Front {
            player,
            tab: init["tab"].as_str().and_then(Tab::parse).unwrap_or(Tab::Home),
            out: vec![],
            encoders: init["encoders"].as_array().into_iter().flatten().filter_map(|e| e.as_str().map(String::from)).collect(),
            native: (init["native"][0].as_u64().unwrap_or(1920) as u32, init["native"][1].as_u64().unwrap_or(1080) as u32),
            monitors: init["monitors"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|m| (m["idx"].as_u64().unwrap_or(0) as u32, format!("{} · {}×{}", m["name"].as_str().unwrap_or(""), m["w"], m["h"])))
                .collect(),
            outputs: pairs(&init["outputs"], "id", "name"),
            inputs: pairs(&init["inputs"], "id", "name"),
            gpus: pairs(&init["gpus"], "id", "name"),
            ffmpeg_ok: init["ffmpeg_ok"].as_bool() != Some(false),
            ff_installing: false,
            cpu_temp: init["cpu_temp"].as_bool() != Some(false),
            gpu_names: init["gpu_names"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default(),
            gpu_scale: init["gpu_scale"].as_bool(),
            elevated: init["elevated"].as_bool().unwrap_or(false),
            autostart: init["autostart"].as_bool().unwrap_or(false),
            admin_busy: false,
            admin_note_closed: false,
            pending: Map::new(),
            flush_at: None,
            save_msg: None,
            folds,
            subs: HashMap::new(),
            fader_hold: None,
            sub_on: None,
            grp_sub: None,
            hk: [hk("clip"), hk("rec"), hk("bar"), hk("overlay"), hk("clipping"), hk("mark")],
            conflicts: init["hotkey_conflicts"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(pretty)).collect(),
            hk_wait: None,
            update: init["update"].as_str().map(String::from),
            upd_notes: None,
            upd_text: None,
            upd_ready: init["update_ready"] == true,
            upd_err: None,
            recording: init["recording"].as_bool().unwrap_or(false),
            rec_t0: now - Duration::from_secs(init["rec_secs"].as_u64().unwrap_or(0)),
            free: HashMap::new(),
            vids: None,
            home_asked: false,
            game: None,
            marks: None,
            home_play: false,
            nav_hit: vec![],
            tl_scrub: false,
            poster: None,
            game_icons: Default::default(),
            v_sel: None,
            v_multi: Default::default(),
            v_pending: None,
            v_anchor: None,
            ren: None,
            del_box: false,
            del_ask: false,
            thumbs: HashMap::new(),
            p_idle: now,
            p_mouse: (-1.0, -1.0),
            p_scrub: false,
            preview: Default::default(),
            fullscreen: false,
            maximized: false,
            tip: None,
            tip_box: None,
            ctx: None,
            gpu: init["gpu"]["name"].as_str().map(|n| (n.to_string(), init["gpu"]["driver"].as_str().unwrap_or("").to_string())),
            drv: Drv::default(),
            tools: Tools::default(),
            levels: (0.0, 0.0),
            vu: Default::default(),
            levels_at: now,
            toasts: vec![],
            film: film(),
            intro: (cfg.intro && film().is_none()).then_some(now),
            closing: None,
            next: None,
            cfg_json: None,
            thumb_left: 2,
            thumb_more: false,
            thumb_miss: HashMap::new(),
            thumb_wait: false,
            cfg,
        }
    }

    pub fn send(&mut self, c: Cmd) {
        self.out.push(c);
    }

    /// Change un réglage : affiché tout de suite, envoyé tout de suite s'il ne relance pas la capture,
    /// sinon regroupé pendant 0,7 s (plusieurs clics de suite = une seule relance).
    pub fn set(&mut self, key: &str, value: Value) {
        let mut v = serde_json::to_value(&self.cfg).unwrap_or_default();
        let mut slot = &mut v;
        for part in key.split('.') {
            match slot.get_mut(part) {
                Some(s) => slot = s,
                None => return,
            }
        }
        *slot = value.clone();
        if let Ok(c) = serde_json::from_value::<Config>(v) {
            self.cfg = c;
        }
        self.cfg_json = None;
        self.pending.insert(key.to_string(), value);
        if self.pending.keys().all(|k| LIVE.contains(&k.split('.').next().unwrap_or(""))) {
            self.flush();
        } else {
            self.flush_at = Some(Instant::now() + Duration::from_millis(700));
            self.save_msg = Some(("Enregistrement…".into(), "La capture redémarre avec ces réglages.".into(), None));
        }
    }

    pub fn flush(&mut self) {
        self.flush_at = None;
        if self.pending.is_empty() {
            return;
        }
        let restart = self.pending.keys().any(|k| !LIVE.contains(&k.split('.').next().unwrap_or("")));
        let values = std::mem::take(&mut self.pending);
        self.send(Cmd::SetMany(values));
        self.save_msg = restart.then(|| ("Réglages enregistrés".into(), "Capture relancée.".into(), Some(Instant::now() + Duration::from_millis(1800))));
    }

    pub fn select_tab(&mut self, t: Tab) {
        // On quitte le lecteur (Mes vidéos, ou le grand cadre de l'accueil) : pause.
        if matches!(self.tab, Tab::Videos | Tab::Home) && t != self.tab {
            self.home_play = false;
            self.player.pause();
        }
        self.tab = t;
        match t {
            Tab::Videos | Tab::Home => self.send(Cmd::Videos),
            Tab::Drivers if !self.drv.asked => self.check_driver(),
            _ => {}
        }
    }

    pub fn check_driver(&mut self) {
        self.drv = Drv { asked: true, ..Default::default() };
        let b = self.cfg.driver_branch.clone();
        self.send(Cmd::DriverCheck(b));
    }

    pub fn toast(&mut self, kind: &str, text: &str, path: Option<PathBuf>) {
        self.toasts.push(Toast { kind: kind.into(), text: text.into(), path, t0: Instant::now(), out: None });
    }

    /// Marque-pages de la vidéo affichée (en secondes depuis son début), lus une fois par vidéo.
    pub fn marks_of_current(&mut self) -> Vec<f64> {
        let Some(p) = self.cur().map(|v| v.path.clone()) else { return vec![] };
        if self.marks.as_ref().is_none_or(|(q, _)| *q != p) {
            let m = crate::library::read_times(&p, crate::library::MARKS).unwrap_or_default();
            self.marks = Some((p, m));
        }
        self.marks.as_ref().map(|(_, m)| m.clone()).unwrap_or_default()
    }

    pub fn cur(&self) -> Option<&Vid> {
        let sel = self.v_sel.as_ref()?;
        self.vids.as_ref()?.iter().find(|v| &v.path == sel)
    }

    /// Choisit une vidéo : le lecteur l'ouvre à l'arrêt, sur sa première image.
    pub fn pick(&mut self, path: Option<PathBuf>) {
        self.v_sel = path;
        (self.ren, self.del_box) = (None, false);
        match self.cur().map(|v| (v.path.clone(), v.secs, v.audio, v.video)) {
            Some((p, secs, audio, true)) => self.player.open(&p, secs, audio),
            _ => self.player.close(),
        }
    }

    fn save_folds(&self) {
        let _ = std::fs::create_dir_all(crate::config::dir());
        let _ = std::fs::write(crate::config::dir().join("ui.json"), serde_json::to_vec(&self.folds).unwrap_or_default());
    }

    pub fn fold(&mut self, key: &str) -> bool {
        self.folds.get(key).copied().unwrap_or(false)
    }

    pub fn toggle_fold(&mut self, key: &str) {
        let v = !self.fold(key);
        self.folds.insert(key.to_string(), v);
        self.save_folds();
    }

    /// Message venu du reste de Clipper (event.rs).
    pub fn on(&mut self, e: &Event) {
        match e {
            Event::Update(v) => self.update = v.clone(),
            Event::Config(c) => {
                let mut c = (**c).clone();
                // Les changements pas encore envoyés restent affichés.
                if !self.pending.is_empty() {
                    let mut v = serde_json::to_value(&c).unwrap_or_default();
                    for (k, val) in &self.pending {
                        set_path(&mut v, k, val.clone());
                    }
                    c = serde_json::from_value(v).unwrap_or(c);
                }
                self.cfg = c;
                self.cfg_json = None;
                for p in [self.cfg.out_dir.clone(), self.cfg.buffer_dir.clone()] {
                    if !self.free.contains_key(&p) {
                        self.send(Cmd::DiskFree(p));
                    }
                }
            }
            Event::Hotkeys { keys, conflicts } => {
                self.hk = [keys.clip.clone(), keys.rec.clone(), keys.bar.clone(), keys.overlay.clone(), keys.clipping.clone(), keys.mark.clone()];
                self.conflicts = conflicts.iter().map(|c| pretty(c)).collect();
            }
            Event::UpdateReady => self.upd_ready = true,
            Event::UpdateState { ok, text } => {
                if *ok {
                    self.upd_text = Some(text.clone());
                } else {
                    // Message dans l'encadré de la page de mise à jour (les notifications n'y sont pas dessinées).
                    self.upd_text = None;
                    self.upd_err = Some(text.clone());
                }
            }
            Event::Gpu { name, driver } => self.gpu = Some((name.clone(), driver.clone())),
            Event::State { recording, rec_secs } => {
                self.recording = *recording;
                self.rec_t0 = Instant::now() - Duration::from_secs(*rec_secs);
            }
            Event::Toast { kind, text, path } => {
                self.toast(kind.name(), text, path.clone());
                self.game = None; // un clip vient peut-être d'un autre jeu
                self.game_icons.retain(|_, i| i.is_some()); // icône d'un nouveau jeu : relue
                if matches!(self.tab, Tab::Videos | Tab::Home) && *kind != ToastKind::Error {
                    self.send(Cmd::Videos);
                }
            }
            Event::Folder { key, path, free_bytes } => {
                self.free.insert(path.clone(), *free_bytes);
                match key.as_str() {
                    "buffer_dir" => self.cfg.buffer_dir = path.clone(),
                    _ => self.cfg.out_dir = path.clone(),
                }
            }
            Event::Disk { path, free_bytes } => {
                self.free.insert(path.clone(), *free_bytes);
            }
            Event::ThumbsReady => {
                // Miniatures manquantes refaites en tâche de fond : relues tout de suite.
                self.thumbs.retain(|_, t| t.is_some());
                self.thumb_miss.clear();
                self.marks = None; // marque-pages posés entre-temps : relus
            }
            Event::Videos(items) => {
                let vids: Vec<Vid> = items
                    .iter()
                    .map(|v| Vid {
                        // Clé de la miniature (stable au renommage).
                        stem: v.thumb.clone(),
                        path: v.path.clone(),
                        name: v.name.clone(),
                        rec: v.rec,
                        bytes: v.bytes,
                        secs: v.secs,
                        date: v.date,
                        audio: v.audio,
                        video: v.video,
                    })
                    .collect();
                // Miniatures des vidéos disparues : mémoire rendue.
                self.thumbs.retain(|k, _| vids.iter().any(|v| v.stem == k.trim_end_matches('#')));
                // Liste relue (nouveau clip, onglet rouvert) : les miniatures absentes sont réessayées.
                self.thumbs.retain(|_, t| t.is_some());
                self.thumb_miss.clear();
                self.marks = None; // marque-pages posés entre-temps : relus
                let had = self.v_sel.clone();
                // Vidéos cochées disparues (supprimées, renommées) : retirées de la sélection.
                self.v_multi.retain(|p| vids.iter().any(|v| &v.path == p));
                self.vids = Some(vids);
                let has = |p: &PathBuf| self.vids.as_ref().is_some_and(|l| l.iter().any(|v| &v.path == p));
                if let Some(p) = self.v_pending.take().filter(|p| has(p)) {
                    self.pick(Some(p));
                } else if had.as_ref().is_some_and(|p| !has(p)) {
                    self.pick(None);
                } else if had.is_none() {
                    let first = self.vids.as_ref().and_then(|l| l.first()).map(|v| v.path.clone());
                    if first.is_some() {
                        self.pick(first);
                    }
                }
            }
            Event::NoGpu => self.gpu = None,
            Event::Driver { status, installed, latest, error } => {
                let d = &mut self.drv;
                (d.status, d.error, d.latest) = (status.clone(), error.clone(), latest.clone());
                if !installed.is_empty() {
                    d.installed = installed.clone();
                    if let Some(g) = &mut self.gpu {
                        g.1 = d.installed.clone();
                    }
                }
                (d.confirm, d.phase) = (false, String::new());
            }
            Event::DriverProgress(step) => {
                let d = &mut self.drv;
                match step {
                    DriverStep::Error(err) => {
                        (d.phase, d.prog_err) = (String::new(), err.clone());
                        d.status = "error".into();
                        d.error = format!("Installation interrompue : {}.", if d.prog_err.is_empty() { "erreur inconnue" } else { &d.prog_err });
                    }
                    DriverStep::Download { done, total } => (d.phase, d.done, d.total) = ("download".into(), *done, *total),
                    DriverStep::Install => (d.phase, d.done, d.total) = ("install".into(), 0, 0),
                    DriverStep::Done => {
                        (d.phase, d.done, d.total) = ("done".into(), 0, 0);
                        let b = self.cfg.driver_branch.clone();
                        self.send(Cmd::DriverCheck(b)); // version installée relue
                    }
                }
            }
            Event::Clean(items) => {
                self.tools.scanning = false;
                self.tools.confirm = false;
                self.tools.items = Some(
                    items
                        .iter()
                        .map(|c| CleanItem { id: c.id.clone(), name: c.name.clone(), bytes: c.bytes, files: c.files, admin: c.admin, warn: c.warn.clone(), on: c.default && c.bytes > 0 })
                        .collect(),
                );
            }
            Event::CleanDone { freed, skipped } => {
                self.tools.running = false;
                self.tools.done = Some(format!(
                    "**{} libérés.** {}",
                    bytes(*freed),
                    if *skipped > 0 { format!("{} fichiers en cours d'utilisation ont été ignorés.", thousands(*skipped)) } else { String::new() }
                ));
                self.send(Cmd::CleanScan);
            }
            Event::Ram { before, after, total } => {
                self.tools.ram_wait = false;
                self.tools.ram = Some((*before, *after, *total));
            }
            Event::Levels { game, mic } => self.levels = (*game, *mic),
            Event::Autostart(on) => self.autostart = *on,
            Event::Admin { ok, elevated, .. } => {
                self.admin_busy = false;
                if let Some(e) = elevated {
                    self.elevated = *e;
                }
                if !ok {
                    self.toast("error", "Windows a refusé l'autorisation administrateur.", None);
                }
            }
            Event::Tab(t) => {
                if let Some(t) = Tab::parse(t) {
                    self.select_tab(t);
                }
            }
            // Pour la barre, ou gardé par main.rs.
            Event::Show { .. } | Event::Hide | Event::Overlay(_) | Event::Recent(_) | Event::DriverUrl(_) => {}
        }
    }

    /// Dessine toute la fenêtre et traite les entrées de cette image.
    pub fn frame(&mut self, ui: &mut Ui) {
        let now = ui.now;
        crate::gfx::OG.store(self.cfg.theme == "og", std::sync::atomic::Ordering::Relaxed);
        self.next = None;
        self.cfg_json = None;
        (self.thumb_left, self.thumb_more, self.thumb_wait) = (2, false, false);
        ui.begin();
        ui.c.clear(pal::BODY);
        let (w, h) = ui.c.size();
        if self.update.is_none() && self.film.is_none() {
            self.keys(ui);
        }
        if self.film.is_some() {
            self.film_layer(ui, w, h);
        } else         if let Some(v) = self.update.clone() {
            // Nouvelle version publiée : page imposée, ni onglets ni raccourcis tant qu'elle n'est pas installée.
            self.update_page(ui, w, h, &v);
        } else if self.fullscreen && (self.tab == Tab::Videos || (self.tab == Tab::Home && self.home_play)) {
            // Vidéo en grand écran : le lecteur occupe toute la fenêtre.
            if self.cfg.theme == "v5" {
                self.v5_player_view(ui, r(0.0, 0.0, w, h), 0.0);
            } else {
                self.player_view(ui, r(0.0, 0.0, w, h), 0.0);
            }
        } else {
            self.sub_on = None; // chaque onglet déclare ses sous-onglets en se dessinant
            // Mise en page de l'apparence choisie (navigation, barre de titre, cadre du corps) : front_theme*.rs.
            match self.cfg.theme.as_str() {
                "og" => self.og_layout(ui, w, h),
                "v1" => self.v1_layout(ui, w, h),
                "v2" => self.v2_layout(ui, w, h),
                "v3" => self.v3_layout(ui, w, h),
                "v5" => self.v5_layout(ui, w, h),
                _ => self.v4_layout(ui, w, h),
            }
            self.overlays(ui, w, h);
            ui.popups();
            ui.c.border(r(0.0, 0.0, w, h), 0.0, 1.0, hex(0x35304c));
        }
        self.intro_layer(ui, w, h);
        if let Some(t) = self.closing {
            // Fondu de fermeture : le contenu s'efface vers la couleur de fond, puis la fenêtre est fermée.
            let k = (now.duration_since(t).as_secs_f32() / 0.16).min(1.0);
            ui.c.rect(r(0.0, 0.0, w, h), pal::BODY.a(k));
            ui.s.animating = true;
            if k >= 1.0 {
                self.closing = None;
                self.send(Cmd::Close { refocus: true });
            }
        }
        ui.end();
        // Envoi différé des réglages qui relancent la capture.
        if let Some(t) = self.flush_at {
            if now >= t {
                self.flush();
            } else {
                self.wake_in(t - now);
            }
        }
        if let Some((_, _, Some(t))) = &self.save_msg {
            if now >= *t {
                self.save_msg = None;
            } else {
                let d = *t - now;
                self.wake_in(d);
            }
        }
        if self.recording {
            self.wake_in(Duration::from_millis(400));
        }
        if self.tab == Tab::Audio && !self.cfg.audio_tracks.is_empty() {
            // Niveaux en direct : demandés 15 fois par seconde, seulement quand l'onglet est affiché.
            if now.duration_since(self.levels_at) >= Duration::from_millis(66) {
                self.levels_at = now;
                self.send(Cmd::Levels);
            }
            self.wake_in(Duration::from_millis(66));
        }
        if self.player.tick() {
            self.wake_in(Duration::from_millis(if self.player.t.playing { 100 } else { 60 }));
        }
        if self.thumb_wait {
            self.wake_in(Duration::from_secs(1)); // miniature d'un clip tout neuf : relue dans une seconde
        }
        if self.thumb_more {
            self.wake_in(Duration::from_millis(16)); // miniatures restantes : image suivante
        }
    }

    /// Valeur d'un réglage (premier niveau) lue dans le JSON de l'image en cours.
    pub fn cfg_get(&mut self, key: &str) -> Option<Value> {
        if self.cfg_json.is_none() {
            self.cfg_json = serde_json::to_value(&self.cfg).ok();
        }
        self.cfg_json.as_ref().and_then(|v| v.get(key).cloned())
    }

    pub fn wake_in(&mut self, d: Duration) {
        self.next = Some(self.next.map_or(d, |n| n.min(d)));
    }

    fn keys(&mut self, ui: &mut Ui) {
        // Saisie d'un raccourci : la prochaine combinaison avec Ctrl, Alt ou Maj devient le raccourci.
        if let Some(i) = self.hk_wait {
            for k in &ui.i.keys {
                if k == "Escape" {
                    self.hk_wait = None;
                    return;
                }
                let modifier = ["Control", "Alt", "Shift", "Super", "Meta"].iter().any(|m| k.starts_with(m));
                if modifier || !(ui.i.ctrl || ui.i.alt || ui.i.shift) || k.starts_with("Unidentified") {
                    continue;
                }
                let mut parts = vec![];
                if ui.i.ctrl {
                    parts.push("Ctrl");
                }
                if ui.i.alt {
                    parts.push("Alt");
                }
                if ui.i.shift {
                    parts.push("Shift");
                }
                parts.push(k.as_str());
                let combo = parts.join("+");
                self.hk[i] = Some(pretty(&combo));
                self.hk_wait = None;
                self.set(HK[i].1, json!(combo));
                return;
            }
            return;
        }
        if ui.i.key("F11") {
            self.toggle_max();
        }
        if ui.i.key("Escape") {
            // Échap ferme d'abord ce qui est ouvert (menu, liste, champ, renommage, suppression), puis la
            // vidéo en grand écran, puis restaure la fenêtre agrandie.
            let busy = self.ctx.is_some() || ui.s.popup.is_some() || ui.s.focus != 0 || self.ren.is_some() || self.del_box || !self.v_multi.is_empty();
            self.ctx = None;
            if self.fullscreen {
                self.set_fullscreen(false);
            } else if !self.v_multi.is_empty() && !self.del_box && ui.s.focus == 0 {
                self.v_multi.clear();
            } else if self.maximized && !busy {
                self.toggle_max();
            }
        }
        if ui.i.ctrl && ui.i.key("KeyS") {
            self.flush();
        }
    }

    pub fn set_fullscreen(&mut self, on: bool) {
        self.fullscreen = on;
        self.send(Cmd::Fullscreen(on));
    }

    /// Agrandit la fenêtre, ou la remet à sa taille et sa place d'avant (gardées par Windows).
    pub fn toggle_max(&mut self) {
        self.maximized = !self.maximized; // icône à jour tout de suite, confirmée au dessin suivant
        self.send(Cmd::Maximize(self.maximized));
    }

    /// Info-bulle sous un bouton survolé plus de 0,5 s (un seul calque, rien tant que la souris bouge ailleurs).
    pub(crate) fn tooltip(&mut self, ui: &mut Ui, wid: u64, q: R, text: &str) {
        self.tooltip_at(ui, wid, q, text, false);
    }
    /// Info-bulle à droite d'une case (rail de navigation).
    pub(crate) fn tooltip_side(&mut self, ui: &mut Ui, wid: u64, q: R, text: &str) {
        self.tooltip_at(ui, wid, q, text, true);
    }
    fn tooltip_at(&mut self, ui: &mut Ui, wid: u64, q: R, text: &str, side: bool) {
        let hot = ui.hot(q) && ui.s.active == 0;
        match self.tip {
            Some((i, _)) if i == wid && !hot => self.tip = None,
            Some((i, _)) if i == wid => {}
            _ if hot => self.tip = Some((wid, ui.now)),
            _ => {}
        }
        let Some((_, t0)) = self.tip.filter(|(i, _)| *i == wid) else { return };
        let wait = Duration::from_millis(500).saturating_sub(ui.now.duration_since(t0));
        if !wait.is_zero() {
            return self.wake_in(wait);
        }
        let tw = text_w(text, F::s(12.0, 500)) + 20.0;
        let (sw, sh) = ui.c.size();
        // Dessinée après le contenu de l'onglet (overlays), sinon il la recouvrait. Rail de gauche (`side`) : à
        // droite de la case ; sinon sous le bouton, ou au-dessus s'il est en bas de la fenêtre.
        let b = if side {
            r(q.right() + 8.0, q.cy() - 13.0, tw, 26.0)
        } else {
            let y = if q.bottom() + 6.0 + 26.0 > sh - 60.0 { q.y - 6.0 - 26.0 } else { q.bottom() + 6.0 };
            r((q.cx() - tw / 2.0).min(sw - 8.0 - tw).max(8.0), y, tw, 26.0)
        };
        self.tip_box = Some((b, text.to_string()));
    }

    /// Corps de l'onglet en cours (commun à toutes les apparences ; l'accueil est propre à chacune).
    pub(crate) fn tab_body(&mut self, ui: &mut Ui, body: R) {
        match self.tab {
            Tab::Home => {}
            Tab::Clip => self.tab_clip(ui, body),
            Tab::Audio => self.tab_audio(ui, body),
            Tab::Videos => self.tab_videos(ui, body),
            Tab::Drivers => self.tab_drivers(ui, body),
            Tab::Tools => self.tab_tools(ui, body),
            Tab::Stats => self.tab_stats(ui, body),
            Tab::Advanced => self.tab_advanced(ui, body),
            Tab::Look => self.tab_look(ui, body),
        }
    }

    /// Glisser la fenêtre : appui dans la barre de titre (`top` px), hors de tout contrôle et des cases `skip`.
    /// Double-clic : agrandir / restaurer, comme une fenêtre de Windows.
    pub(crate) fn drag_zone(&mut self, ui: &mut Ui, top: f32, skip: &[R]) {
        if ui.i.pressed && ui.s.active == 0 && ui.i.mouse.1 < top && ui.i.mouse.1 >= 0.0 && !skip.iter().any(|q| q.has(ui.i.mouse)) && ui.s.popup.is_none() && self.intro.is_none() {
            if ui.i.dbl {
                self.toggle_max();
            } else {
                self.send(Cmd::Drag);
            }
        }
    }

    /// Notifications, menu du clic droit, bandeau « Enregistrement… ».
    fn overlays(&mut self, ui: &mut Ui, w: f32, h: f32) {
        let now = ui.now;
        if let Some((b, text)) = self.tip_box.take() {
            ui.overlay(|ui| {
                ui.c.shadow(b, 6.0, 4.0, 10.0, pal::BLACK.a(0.4));
                ui.c.rrect(b, 6.0, pal::RAISE);
                ui.c.border(b, 6.0, 1.0, pal::LINE2);
                ui.c.text_in(b, 0, &text, F::s(12.0, 500), pal::TEXT);
            });
        }
        // (Pas en administrateur : bandeau de l'accueil, voir front_home.rs.)
        // bandeau des réglages
        // En bas à droite : dans le coin du panneau flottant (plein écran), sinon au bord de la fenêtre.
        let mut bottom = if self.cfg.theme == "v4" { h - crate::front_home::EDGE - 8.0 } else { h - 16.0 };
        if let Some((t, hint, _)) = self.save_msg.clone() {
            let bw = (28.0 + text_w(&t, F::s(13.0, 600)).max(text_w(&hint, F::s(12.0, 400)))).ceil();
            let q = r(w - 16.0 - bw, bottom - 54.0, bw, 54.0);
            ui.overlay(|ui| {
                ui.c.shadow(q, 10.0, 8.0, 14.0, pal::BLACK.a(0.45));
                ui.c.rrect(q, 10.0, pal::RAISE);
                ui.c.border(q, 10.0, 1.0, pal::LINE);
                ui.c.text(q.x + 14.0, q.y + 9.0, 18.0, &t, F::s(13.0, 600), pal::TEXT);
                ui.c.text(q.x + 14.0, q.y + 29.0, 17.0, &hint, F::s(12.0, 400), pal::TEXT3);
            });
            bottom = q.y - 8.0;
        }
        // notifications
        let mut i = 0;
        let mut action: Option<(usize, bool)> = None;
        while i < self.toasts.len() {
            let t = &self.toasts[i];
            let life = Duration::from_millis(if t.kind == "error" { 9000 } else { 6000 });
            let age = now.duration_since(t.t0);
            let (mut alpha, mut dy) = (ease(age.as_secs_f32() / 0.45), 10.0 * (1.0 - ease(age.as_secs_f32() / 0.45)));
            let out = t.out.or((age >= life).then(|| t.t0 + life));
            if let Some(o) = out {
                let k = now.saturating_duration_since(o).as_secs_f32() / 0.25;
                if k >= 1.0 {
                    self.toasts.remove(i);
                    continue;
                }
                (alpha, dy) = (1.0 - k, 6.0 * k);
            }
            let t = &self.toasts[i];
            let title = match t.kind.as_str() {
                "clip" => "Clip enregistré",
                "rec" => "REC enregistré",
                "error" => "Erreur",
                _ => "Clipper",
            };
            let sp = md(&t.text, F::s(12.0, 400), pal::TEXT2, 500, pal::TEXT2);
            let th = ui.c.para(0.0, 0.0, 340.0 - 14.0 - 7.0 - 12.0 - 12.0 - 28.0 - 10.0, 17.4, &sp, false);
            let see = t.kind != "error" && t.path.is_some();
            let hh = 12.0 + 20.0 + 4.0 + th + if see { 8.0 + 32.0 } else { 0.0 } + 12.0;
            let q = r(w - 16.0 - 340.0, bottom - hh + dy, 340.0, hh);
            let err = t.kind == "error";
            ui.cover(q);
            let (close, view) = ui.overlay(|ui| {
                ui.c.shadow(q, 8.0, 8.0, 14.0, pal::BLACK.a(0.5 * alpha));
                ui.c.rrect(q, 8.0, hex(0x1c1a28).a(0.97 * alpha));
                ui.c.border(q, 8.0, 1.0, hex(0x3e385a).a(alpha));
                ui.led(q.x + 17.5, q.y + 22.0, 7.0, if err { pal::REC } else { pal::OK }.a(alpha));
                ui.c.text(q.x + 33.0, q.y + 12.0, 20.0, title, F::s(14.0, 600), pal::TEXT.a(alpha));
                let spa: Vec<_> = sp.iter().map(|s| crate::gfx::Span { c: s.c.a(alpha), ..s.clone() }).collect();
                ui.c.para(q.x + 33.0, q.y + 36.0, q.w - 33.0 - 50.0, 17.4, &spa, true);
                let close = ui.wbtn(idn("toast-x", i), r(q.right() - 38.0, q.y + 12.0, 28.0, 28.0), "x", false);
                let view = see && ui.btn(idn("toast-see", i), r(q.x + 33.0, q.bottom() - 44.0, Ui::btn_w("Voir", false, Btn::N), 32.0), "Voir", None, Btn::N);
                (close, view)
            });
            if close || view {
                action = Some((i, view));
            }
            bottom = q.y - dy - 8.0;
            if alpha < 1.0 || out.is_some() {
                ui.s.animating = true;
            } else {
                let rest = life.saturating_sub(age);
                self.wake_in(rest);
            }
            i += 1;
        }
        if let Some((i, view)) = action {
            if view {
                self.v_pending = self.toasts[i].path.clone();
                self.select_tab(Tab::Videos);
            }
            self.toasts[i].out = Some(now);
        }
        // menu du clic droit sur un clip
        if let Some((path, (mx, my))) = self.ctx.clone() {
            let items = [
                ("play", "clip", "Lire ici", false),
                ("open", "arrow", "Ouvrir avec le lecteur", false),
                ("open_folder", "folder", "Ouvrir le dossier", false),
                ("discord10", "dl", "Pour Discord (10 Mo)", false),
                ("discord50", "dl", "Pour Discord Nitro (50 Mo)", false),
                ("vfill", "screen", "Vertical, image entière", false),
                ("vcrop", "screen", "Vertical, recadré au centre", false),
                ("rename", "pen", "Renommer", false),
                ("delete", "trash", "Supprimer", true),
            ];
            let mh = 8.0 + items.len() as f32 * 32.0 + 9.0;
            let q = r(mx.min(w - 258.0), my.min(h - mh - 8.0).max(8.0), 250.0, mh);
            ui.s.block = Some(q);
            let mut chosen = None;
            ui.overlay(|ui| {
                ui.c.shadow(q, 8.0, 8.0, 14.0, pal::BLACK.a(0.5));
                ui.c.rrect(q, 8.0, pal::RAISE);
                ui.c.border(q, 8.0, 1.0, pal::LINE);
                let mut y = q.y + 4.0;
                for (n, (act, icon, label, danger)) in items.iter().enumerate() {
                    if *danger {
                        ui.c.rect(r(q.x + 6.0, y + 4.0, q.w - 12.0, 1.0), pal::LINE);
                        y += 9.0;
                    }
                    let cell = r(q.x + 4.0, y, q.w - 8.0, 32.0);
                    if ui.hot(cell) {
                        ui.c.rrect(cell, 5.0, pal::RAISE_H);
                    }
                    if ui.click(idn("ctx", n), cell) {
                        chosen = Some(*act);
                    }
                    let fg = if *danger { hex(0xff8f7d) } else { pal::TEXT };
                    ui.c.icon(icon, cell.x + 10.0, cell.y + 8.5, 15.0, if *danger { fg } else { pal::TEXT3 });
                    ui.c.text(cell.x + 35.0, cell.y, 32.0, label, F::s(13.0, 400), fg);
                    y += 32.0;
                }
            });
            if let Some(act) = chosen {
                self.ctx = None;
                ui.s.block = None;
                match act {
                    "open" => self.send(Cmd::Video(VideoAct::Open, path)),
                    "open_folder" => self.send(Cmd::Video(VideoAct::OpenFolder, path)),
                    "discord10" => self.send(Cmd::Video(VideoAct::Discord(10_000_000), path)),
                    "discord50" => self.send(Cmd::Video(VideoAct::Discord(50_000_000), path)),
                    "vfill" => self.send(Cmd::Video(VideoAct::Vertical(true), path)),
                    "vcrop" => self.send(Cmd::Video(VideoAct::Vertical(false), path)),
                    "play" => {
                        self.pick(Some(path));
                        self.player.toggle();
                    }
                    "rename" => {
                        self.pick(Some(path));
                        self.ren = self.cur().map(|v| v.name.rsplit_once('.').map_or(v.name.clone(), |(a, _)| a.to_string()));
                        (ui.s.focus, ui.s.sel_all) = (id("renIn"), id("renIn"));
                    }
                    _ => {
                        self.pick(Some(path));
                        self.ask_delete();
                    }
                }
            } else if (ui.i.pressed || ui.i.rpressed) && !q.has(ui.i.mouse) {
                self.ctx = None;
                ui.s.block = None;
            }
        }
    }

    pub fn ask_delete(&mut self) {
        if self.cfg.delete_confirm {
            (self.del_box, self.del_ask, self.ren) = (true, false, None);
        } else {
            self.do_delete();
        }
    }

    pub fn do_delete(&mut self) {
        if !self.v_multi.is_empty() {
            // Plusieurs vidéos : une seule commande, la liste est relue une fois à la fin.
            if self.v_sel.as_ref().is_some_and(|p| self.v_multi.contains(p)) {
                self.player.close();
            }
            let paths = std::mem::take(&mut self.v_multi);
            self.send(Cmd::DeleteVideos(paths.into_iter().collect()));
        } else if let Some(p) = self.v_sel.clone() {
            self.player.close();
            self.send(Cmd::Video(VideoAct::Delete, p));
        }
        self.del_box = false;
    }

    /// Nouvelle version disponible : page imposée à l'ouverture (rien d'autre tant qu'elle n'est pas installée).
    /// Logo en haut à droite, encadré centré en anglais, petit cœur au trait orange du logo. L'installateur est
    /// le plus souvent déjà téléchargé et vérifié en tâche de fond : le clic l'installe tout de suite.
    fn update_page(&mut self, ui: &mut Ui, w: f32, h: f32, v: &str) {
        ui.c.rect(r(0.0, 0.0, w, h), pal::GROUND);
        // Deux halos d'accent décalés : de la profondeur sans image à charger.
        ui.c.glow(w * 0.3, h * 0.25, 420.0, pal::SIGNAL.a(0.10));
        ui.c.glow(w * 0.75, h * 0.8, 380.0, pal::SIGNAL.a(0.06));
        ui.c.border(r(0.0, 0.0, w, h), 0.0, 1.0, hex(0x35304c));
        let lf = F::s(15.0, 700).ls(-0.01);
        crate::gfx::logo(ui.c, 22.0, 17.0, 22.0, 1.0, tiny_skia::Transform::identity());
        ui.c.text(52.0, 13.0, 30.0, "Clipper", lf, pal::TEXT);
        // Encadré centré.
        let q = r(((w - 460.0) / 2.0).round(), ((h - 384.0) / 2.0).round(), 460.0, 384.0);
        ui.c.shadow(q, 18.0, 20.0, 36.0, pal::BLACK.a(0.55));
        ui.c.rrect(q, 18.0, pal::PANEL);
        ui.c.border(q, 18.0, 1.0, pal::LINE2);
        let centered = |ui: &mut Ui, y: f32, lh: f32, t: &str, f: F, col: Col| {
            ui.c.text(q.x + ((q.w - text_w(t, f)) / 2.0).round(), y, lh, t, f, col);
        };
        // Pastille « 2.1.0 → 2.2.0 ».
        let badge = format!("{}  →  {v}", env!("CARGO_PKG_VERSION"));
        let bf = F::m(12.0, 600);
        let bw = text_w(&badge, bf) + 28.0;
        let bq = r(q.x + ((q.w - bw) / 2.0).round(), q.y + 26.0, bw, 26.0);
        ui.c.rrect(bq, 13.0, pal::SIGNAL.a(0.14));
        ui.c.border(bq, 13.0, 1.0, pal::SIGNAL.a(0.5));
        ui.c.text_in(bq, 0, &badge, bf, pal::SIGNAL_TEXT);
        crate::gfx::heart(ui.c, q.x + (q.w - 34.0) / 2.0, q.y + 72.0, 34.0, 1.0);
        centered(ui, q.y + 118.0, 32.0, "A new version is here", F::s(24.0, 700).ls(-0.015), pal::TEXT);
        centered(ui, q.y + 152.0, 20.0, &format!("Clipper {v} is ready to install."), F::s(13.0, 400), pal::TEXT3);
        let busy = self.upd_text.is_some();
        let label = self.upd_text.clone().unwrap_or_else(|| "Download the new version".into());
        let b = r(q.x + 40.0, q.y + 196.0, q.w - 80.0, 46.0);
        if ui.btn(id("upd-go"), b, &label, (!busy).then_some("dl"), Btn::P.off(busy)) && self.upd_notes.is_none() {
            self.upd_err = None;
            self.upd_text = Some(if self.upd_ready { "Installing…" } else { "Downloading…" }.into());
            self.send(Cmd::UpdateInstall);
        }
        let nb = r(q.x + 40.0, b.bottom() + 10.0, q.w - 80.0, 38.0);
        if ui.btn(id("upd-notes"), nb, "Read the patch notes", Some("info"), Btn::N) && self.upd_notes.is_none() {
            let n = crate::update::notes();
            self.upd_notes = Some(if n.trim().is_empty() { "No notes were published for this version.".into() } else { n });
        }
        match &self.upd_err {
            Some(e) => centered(ui, nb.bottom() + 18.0, 18.0, e, F::s(12.0, 400), hex(0xffb4a8)),
            None => centered(ui, nb.bottom() + 18.0, 18.0, "Your clips and settings are kept.", F::s(12.0, 400), pal::TEXT3),
        }
        centered(ui, q.bottom() - 34.0, 18.0, "Thanks for clipping with us", F::s(12.0, 500), pal::SIGNAL.a(0.85));
        if self.upd_notes.is_some() {
            self.patch_notes(ui, w, h, v);
        } else if ui.i.pressed && ui.s.active == 0 && !q.has(ui.i.mouse) && self.intro.is_none() {
            // Glisser la fenêtre : appui hors de l'encadré.
            self.send(Cmd::Drag);
        }
    }

    /// Notes de version par-dessus la page de mise à jour : titres (#), puces (- ou *), **gras** ; défilantes.
    /// Fermées par « Got it », la croix, Échap ou un clic à côté.
    fn patch_notes(&mut self, ui: &mut Ui, w: f32, h: f32, v: &str) {
        let text = self.upd_notes.clone().unwrap_or_default();
        let p = r(((w - 640.0f32.min(w - 60.0)) / 2.0).round(), 40.0, 640.0f32.min(w - 60.0), h - 80.0);
        let mut close = ui.i.key("Escape") || (ui.i.pressed && !p.has(ui.i.mouse));
        ui.overlay(|ui| {
            ui.c.rect(r(0.0, 0.0, w, h), pal::BLACK.a(0.6));
            ui.c.shadow(p, 16.0, 18.0, 34.0, pal::BLACK.a(0.6));
            ui.c.rrect(p, 16.0, pal::BODY);
            ui.c.border(p, 16.0, 1.0, pal::LINE2);
            ui.c.text(p.x + 26.0, p.y + 20.0, 30.0, &format!("What's new in {v}"), F::s(19.0, 700).ls(-0.01), pal::TEXT);
            close |= ui.wbtn(id("notes-x"), r(p.right() - 48.0, p.y + 16.0, 34.0, 34.0), "x", false);
            ui.c.rect(r(p.x + 1.0, p.y + 64.0, p.w - 2.0, 1.0), pal::LINE);
            let view = r(p.x + 1.0, p.y + 65.0, p.w - 2.0, p.h - 65.0 - 66.0);
            let clip = ui.scroll_begin(id("notes"), view);
            let (x, tw) = (p.x + 26.0, p.w - 52.0 - 10.0);
            let mut y = view.y + 16.0;
            for line in text.lines().map(str::trim_end) {
                let t = line.trim_start();
                if t.is_empty() {
                    y += 8.0;
                } else if let Some(hd) = t.strip_prefix('#') {
                    y += 6.0;
                    let s = crate::gfx::md(hd.trim_start_matches('#').trim(), F::s(14.5, 700), pal::TEXT, 700, pal::TEXT);
                    y += ui.c.para(x, y, tw, 22.0, &s, true) + 6.0;
                } else if let Some(b) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
                    ui.c.circle(x + 4.0, y + 10.0, 2.5, pal::SIGNAL);
                    let s = crate::gfx::md(b, F::s(13.0, 400), pal::TEXT2, 650, pal::TEXT);
                    y += ui.c.para(x + 16.0, y, tw - 16.0, 20.0, &s, true) + 4.0;
                } else {
                    let s = crate::gfx::md(t, F::s(13.0, 400), pal::TEXT2, 650, pal::TEXT);
                    y += ui.c.para(x, y, tw, 20.0, &s, true) + 4.0;
                }
            }
            ui.scroll_end(id("notes"), view, y + 16.0 - view.y, clip);
            ui.c.rect(r(p.x + 1.0, p.bottom() - 66.0, p.w - 2.0, 1.0), pal::LINE);
            close |= ui.btn(id("notes-ok"), r(p.right() - 26.0 - 120.0, p.bottom() - 50.0, 120.0, 36.0), "Got it", None, Btn::P);
        });
        if close {
            self.upd_notes = None;
        }
    }

    /// Vidéo d'accueil en plein écran, avec son. Fin, « Passer » ou Échap : plus jamais montrée.
    fn film_layer(&mut self, ui: &mut Ui, w: f32, h: f32) {
        let Some((path, started)) = self.film.clone() else { return };
        if !started {
            self.player.open_playing(&path, 60.0, 1);
            self.film = Some((path, true));
        }
        let full = r(0.0, 0.0, w, h);
        ui.c.rect(full, pal::BLACK);
        self.player.set_size(w * ui.c.s, h * ui.c.s);
        self.player.draw(ui.c, full, 1.0);
        let t = &self.player.t;
        let done = started && t.dur > 0.0 && !t.playing && self.player.pos() >= t.dur - 0.1;
        let bw = Ui::btn_w("Passer", false, Btn::N);
        let skip = ui.btn(id("film-skip"), r(w - bw - 24.0, h - 56.0, bw, 32.0), "Passer", None, Btn::N) || ui.i.key("Escape");
        if done || skip {
            self.player.close();
            self.film = None;
            let _ = std::fs::write(crate::config::dir().join("intro-vue.txt"), "");
        }
    }

    /// Intro : le trombone tombe et se clipse sur la page (2,7 s, un clic la passe).
    fn intro_layer(&mut self, ui: &mut Ui, w: f32, h: f32) {
        let Some(t0) = self.intro else { return };
        let t = ui.now.duration_since(t0).as_secs_f32();
        if t >= 2.7 || ui.i.pressed {
            self.intro = None;
            ui.s.animating = true;
            return;
        }
        ui.s.animating = true;
        let fade = if t > 2.2 { 1.0 - ((t - 2.2) / 0.5).min(1.0) } else { 1.0 };
        let c = &mut *ui.c;
        c.rect(r(0.0, 0.0, w, h), pal::GROUND.a(fade));
        let (sx, sy) = ((w - 150.0) / 2.0, (h - 190.0) / 2.0);
        // feuille
        let k = ease(t / 0.8);
        let press = if (1.09..1.44).contains(&t) { 1.0 - 0.015 * (std::f32::consts::PI * (t - 1.09) / 0.35).sin() } else { 1.0 };
        let sh = r(sx, sy + 34.0 + 16.0 * (1.0 - k), 150.0, 156.0 * press);
        c.shadow(sh, 10.0, 18.0, 22.0, pal::BLACK.a(0.45 * k * fade));
        c.rrect(sh, 10.0, pal::PANEL.a(k * fade));
        c.border(sh, 10.0, 1.0, pal::LINE2.a(k * fade));
        for (i, wd) in [114.0, 66.0, 82.0].iter().enumerate() {
            c.rrect(r(sh.x + 18.0, sh.y + 18.0 + i as f32 * 16.0, *wd, 6.0), 3.0, pal::RAISE.a(k * fade));
        }
        // trombone : chute avec rebond, de 0,25 s à 1,45 s
        let ct = ((t - 0.25) / 1.2).clamp(0.0, 1.0);
        if t >= 0.25 {
            let fall = if ct < 0.7 { 1.0 - (1.0 - ct / 0.7).powi(3) } else { 1.0 + 0.06 * (std::f32::consts::PI * (ct - 0.7) / 0.3).sin() * (1.0 - ct) };
            let (dy, rot) = (-120.0 * (1.0 - fall), -22.0 * (1.0 - fall).max(0.0));
            let tf = tiny_skia::Transform::from_rotate_at(rot, w / 2.0, sy + 38.0 + dy).pre_translate(0.0, dy);
            crate::gfx::logo(c, w / 2.0 - 32.0, sy, 64.0, (ct / 0.35).min(1.0) * fade, tf);
        }
        // éclat au moment où il se clipse
        if (1.09..1.79).contains(&t) {
            let ft = (t - 1.09) / 0.7;
            let rad = 45.0 * (0.3 + 1.1 * ft);
            c.arc(w / 2.0, sy + 34.0, rad, 0.0, std::f32::consts::TAU, 2.0, pal::SIGNAL.a(0.9 * (1.0 - ft) * fade));
        }
        if t >= 1.3 {
            let wt = ease((t - 1.3) / 0.6);
            let f = F::s(20.0, 700).ls(-0.01);
            c.text((w - text_w("Clipper", f)) / 2.0, sy + 190.0 + 16.0 + 6.0 * (1.0 - wt), 28.0, "Clipper", f, pal::TEXT.a(wt * fade));
        }
    }

    // ---------- briques de mise en page communes aux onglets ----------

    /// En-tête repliable d'une section (.grp). Renvoie (ouverte, y du contenu).
    pub fn grp(&mut self, ui: &mut Ui, key: &str, title: &str, x: f32, y: f32, w: f32) -> (bool, f32) {
        // Onglet à sous-onglets : seule la section choisie s'affiche, sans titre ni repli (le sous-onglet
        // sert de titre).
        if let Some((pre, sel)) = &self.sub_on {
            if key.split(':').next() == Some(pre.as_str()) {
                let shown = key == sel;
                self.grp_sub = Some(shown);
                return (shown, if shown { y + 18.0 } else { y });
            }
        }
        self.grp_sub = None;
        let open = self.fold(key);
        // Titre lisible d'un coup d'œil (avant : petites capitales de 11 px, on se perdait entre sections).
        let head = r(x, y + 16.0, w, 34.0);
        let hot = ui.hot(head);
        if ui.click(id(key), head) {
            self.toggle_fold(key);
        }
        ui.c.text(x, head.y, 34.0, title, F::s(16.0, 600).ls(-0.01), if hot { pal::WHITE } else { pal::TEXT });
        let rot = ui.anim(id(key) ^ 7, if open { 90.0 } else { 0.0 }, 0.2);
        ui.c.icon_rot("chev", x + w - 16.0, head.y + 9.0, 16.0, if hot { pal::TEXT } else { pal::TEXT3 }, rot);
        (open, y + 16.0 + 34.0 + if open { 14.0 } else { 0.0 })
    }

    /// Sous-onglets en haut d'une colonne de réglages (Capture · Qualité · Raccourcis…) : une seule
    /// sous-catégorie à l'écran au lieu de toutes les sections empilées. Le choix est gardé par onglet.
    /// Renvoie le y sous la barre.
    pub fn subtabs(&mut self, ui: &mut Ui, prefix: &str, items: &[(&str, &str)], x: f32, y: f32, w: f32) -> f32 {
        let cur = self.subs.get(prefix).filter(|k| items.iter().any(|(i, _)| i == k)).cloned().unwrap_or_else(|| items[0].0.to_string());
        // Marges : la barre n'est plus collée aux onglets du haut ni au premier encadré.
        let y = y + 8.0;
        // Colonne étroite (à côté d'une barre latérale) : écarts resserrés, puis police un cran plus petite,
        // pour que le dernier sous-onglet ne déborde jamais de la colonne.
        let fits = |f: F, gap: f32| items.iter().map(|(_, l)| text_w(l, f)).sum::<f32>() + gap * (items.len() as f32 - 1.0) <= w - 8.0;
        let f = if fits(F::s(13.5, 500), 18.0) { F::s(13.5, 500) } else { F::s(12.5, 500) };
        let sum: f32 = items.iter().map(|(_, l)| text_w(l, f)).sum();
        let gap = if items.len() > 1 { ((w - 8.0 - sum) / (items.len() as f32 - 1.0)).clamp(14.0, 28.0) } else { 28.0 };
        let h = 44.0;
        let mut cx = x;
        let mut picked = None;
        for (i, (k, label)) in items.iter().enumerate() {
            let tw = text_w(label, f);
            let q = r(cx - 8.0, y, tw + 16.0, h);
            let on = *k == cur;
            let hot = ui.hot(q);
            if ui.click(idn("sub", i) ^ id(prefix), q) {
                picked = Some(k.to_string());
            }
            ui.c.text(cx, y, h, label, f, if on { pal::TEXT } else if hot { pal::TEXT2 } else { pal::TEXT3 });
            if on {
                ui.c.rect(r(cx, y + h - 2.0, tw, 2.0), pal::SIGNAL);
            }
            cx += tw + gap;
        }
        ui.c.rect(r(x, y + h, w, 1.0), pal::LINE);
        let cur = match picked {
            Some(k) => {
                self.subs.insert(prefix.to_string(), k.clone());
                ui.s.animating = true; // redessin immédiat avec la nouvelle sous-catégorie
                k
            }
            None => cur,
        };
        self.sub_on = Some((prefix.to_string(), cur));
        y + h + 1.0 + 10.0
    }

    /// Section `key` affichée ? Vrai hors sous-onglets ; sinon seulement la sous-catégorie choisie.
    pub fn sub_is(&self, key: &str) -> bool {
        self.sub_on.as_ref().is_none_or(|(pre, sel)| key.split(':').next() != Some(pre.as_str()) || key == sel)
    }

    /// Titre de section sans repli (même place et même style que `grp`) : la section reste ouverte.
    pub fn grp_fixed(&mut self, ui: &mut Ui, title: &str, x: f32, y: f32) -> (bool, f32) {
        ui.c.text(x, y + 16.0, 34.0, title, F::s(16.0, 600).ls(-0.01), pal::TEXT);
        (true, y + 16.0 + 34.0 + 14.0)
    }

    /// Fin de section : marge basse et filet. Renvoie le y de la section suivante.
    pub fn grp_end(&mut self, ui: &mut Ui, open: bool, x: f32, y: f32, w: f32, last: bool) -> f32 {
        match self.grp_sub.take() {
            Some(true) => return y + 20.0,
            Some(false) => return y,
            None => {}
        }
        let y = y + if open { 20.0 } else { 18.0 };
        if !last {
            ui.c.rect(r(x, y, w, 1.0), pal::LINE);
        }
        y + 1.0
    }

    /// Libellé de champ (.f > .lab), colonne de 118 px ; `small` : seconde ligne grise.
    pub fn lab(&self, c: &mut Canvas, x: f32, y: f32, h: f32, label: &str, small: Option<&str>) {
        match small {
            Some(s) => {
                let top = y + (h - 36.0) / 2.0;
                c.text(x, top, 19.0, label, F::s(13.0, 400), pal::TEXT2);
                c.text(x, top + 19.0, 17.0, s, F::s(12.0, 400), pal::TEXT3);
            }
            None => {
                c.text(x, y, h, label, F::s(13.0, 400), pal::TEXT2);
            }
        }
    }

    /// Rangée à interrupteur (.sw-row) : titre, description, interrupteur à droite. Renvoie (clic, hauteur).
    pub fn sw_row(&mut self, ui: &mut Ui, wid: u64, x: f32, y: f32, w: f32, title: &str, hint: &str, on: bool, disabled: bool) -> (bool, f32) {
        ui.c.text(x, y, 19.0, title, F::s(13.0, 500), pal::TEXT);
        let hh = ui.hint(x, y + 21.0, w - 44.0 - 24.0, hint);
        let clicked = ui.switch(wid, x + w - 44.0, y + 1.0, on, disabled);
        (clicked, (21.0 + hh).max(26.0))
    }

    /// Filet entre deux rangées à interrupteur. Renvoie le y de la rangée suivante.
    pub fn sw_sep(&self, c: &mut Canvas, x: f32, y: f32, w: f32) -> f32 {
        c.rect(r(x, y + 14.0, w, 1.0), pal::LINE);
        y + 29.0
    }

    /// Miniature du clip ouvert, à la taille du lecteur, dessinée dans `q` (attente de la 1re image et fondu).
    /// Rangée à part de celle de la grille (clé « nom# ») : sinon les deux tailles se remplaçaient à chaque
    /// dessin. Faux : pas de miniature.
    pub fn player_thumb(&mut self, ui: &mut crate::widgets::Ui, q: R) -> bool {
        let Some(stem) = self.cur().map(|v| v.stem.clone()) else { return false };
        let (w, h) = ((q.w * ui.c.s).round() as u32, (q.h * ui.c.s).round() as u32);
        let key = format!("{stem}#");
        if self.thumbs.get(&key).is_none_or(|t| t.as_ref().is_some_and(|p| (p.width(), p.height()) != (w, h))) {
            self.thumbs.insert(key.clone(), load_thumb(&stem, w, h));
        }
        let Some(Some(img)) = self.thumbs.get(&key) else { return false };
        ui.c.blit(img.data(), img.width(), img.height(), q.x, q.y);
        true
    }

    /// Miniature d'un clip, déjà réduite à `w` x `h` pixels d'écran : décodée et réduite une fois, puis
    /// recopiée telle quelle à chaque dessin (refaite seulement si la taille des cartes change).
    pub fn thumb(&mut self, stem: &str, w: u32, h: u32) -> Option<&tiny_skia::Pixmap> {
        let mut stale = self.thumbs.get(stem).is_none_or(|t| t.as_ref().is_some_and(|p| (p.width(), p.height()) != (w, h)));
        // Miniature absente : elle est faite juste après le clip, en tâche de fond. Relue une fois par seconde,
        // 15 fois au plus (un clip fait pendant un jeu plein écran n'a sa miniature qu'au retour au bureau).
        if matches!(self.thumbs.get(stem), Some(None)) {
            match self.thumb_miss.get(stem) {
                Some((_, n)) if *n >= 15 => {}
                Some((t, _)) if t.elapsed() < Duration::from_secs(1) => self.thumb_wait = true,
                _ => stale = true,
            }
        }
        if stale {
            // Lecture disque + décodage JPEG : au plus 2 par image, sinon le défilement saccadait.
            if self.thumb_left == 0 {
                self.thumb_more = true;
                return None;
            }
            self.thumb_left -= 1;
            let img = load_thumb(stem, w, h);
            if img.is_none() {
                let n = self.thumb_miss.get(stem).map_or(0, |m| m.1);
                self.thumb_miss.insert(stem.to_string(), (Instant::now(), n + 1));
                self.thumb_wait = n + 1 < 15;
            } else {
                self.thumb_miss.remove(stem);
            }
            self.thumbs.insert(stem.to_string(), img);
        }
        self.thumbs.get(stem).and_then(|t| t.as_ref())
    }
}

pub fn load_thumb(stem: &str, w: u32, h: u32) -> Option<tiny_skia::Pixmap> {
    let img = std::fs::read(crate::library::thumb_of_key(stem)).ok().and_then(|b| decode_jpeg(&b))?;
    crate::gfx::fit_cover(&img, w, h)
}

/// JPEG -> tampon BGRA opaque.
pub fn decode_jpeg(b: &[u8]) -> Option<tiny_skia::Pixmap> {
    let mut d = zune_jpeg::JpegDecoder::new(zune_jpeg::zune_core::bytestream::ZCursor::new(b));
    let px = d.decode().ok()?;
    let info = d.info()?;
    let (w, h) = (info.width as u32, info.height as u32);
    let mut pm = tiny_skia::Pixmap::new(w, h)?;
    let n = (w * h) as usize;
    if px.len() < n * 3 {
        return None;
    }
    for (dst, src) in pm.data_mut().chunks_exact_mut(4).zip(px.chunks_exact(3)) {
        dst.copy_from_slice(&[src[2], src[1], src[0], 255]);
    }
    Some(pm)
}

/// Couleur d'une pastille d'état.
pub fn led_col(kind: &str) -> Col {
    match kind {
        "ok" => pal::OK,
        "update" | "warn" => pal::WARN,
        "error" | "rec" => pal::REC,
        _ => pal::LINE2,
    }
}

/// Version personnalisée : « intro.mp4 » posé à côté de clipper.exe par l'installateur, lu au premier lancement.
fn film() -> Option<(PathBuf, bool)> {
    let p = std::env::current_exe().ok()?.with_file_name("intro.mp4");
    (p.exists() && !crate::config::dir().join("intro-vue.txt").exists()).then_some((p, false))
}
