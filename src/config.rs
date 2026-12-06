use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Réglages appliqués sans relancer la capture (aucun trou dans le buffer). Une seule liste pour la fenêtre
/// et pour main.rs : avant, deux copies divergeaient (« mic_muted » instantané pour l'une, relance pour l'autre).
/// Volumes, boost et sourdine du micro : appliqués en direct par le mélangeur audio (audio::Audio::levels).
pub const LIVE: [&str; 33] = [
    "driver_branch", "out_dir", "container", "overlay_mode", "overlay_items", "overlay_corner", "overlay_size", "overlay_opacity", "overlay_refresh_ms",
    "overlay_gpus", "overlay_graphs", "intro", "sounds", "update_check", "delete_permanent", "delete_confirm", "key_clip", "key_rec", "key_bar",
    "key_overlay", "admin_mode", "minimize_to_tray", "key_clipping", "key_mark", "mic_muted", "game_volume", "mic_volume", "mic_boost_db",
    "experimental_kills", "exp_discord_kills", "exp_vertical_kills", "share_detection", "share_asked",
];

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Quality {
    /// Classe de hauteur : 1080, 1440 ou 2160 (la largeur suit le ratio de l'écran).
    pub height: u32,
    /// 30 ou 60.
    pub fps: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub buffer_secs: u32,
    /// Qualité du buffer, donc des Clips et des REC (le REC garde les segments du buffer).
    pub clip: Quality,
    pub encoder: String,
    /// Multiplicateur de débit, 0.5 à 1.5.
    pub quality: f32,
    /// Profil d'encodage : "perf" (Performance maximale, défaut), "balanced" (Équilibré) ou "quality".
    pub profile: String,
    /// "mp4", "mkv" ou "mov" : commun au Clip et au REC.
    pub container: String,
    /// Ancien réglage ("none", "mixed", "split") : sert seulement à migrer vers `audio_tracks`.
    pub audio_mode: String,
    /// Pistes enregistrées, chacune activable : "mix" (tout le son), "game" (PC), "mic" (micro).
    pub audio_tracks: Vec<String>,
    pub out_device: Option<String>,
    pub mic_device: Option<String>,
    pub game_volume: f32,
    pub mic_volume: f32,
    /// Boost du micro en dB (0, 6, 12 ou 20), appliqué en plus du volume, avec limiteur doux.
    pub mic_boost_db: f32,
    pub mic_muted: bool,
    pub key_clip: String,
    pub key_rec: String,
    pub key_bar: String,
    pub out_dir: PathBuf,
    pub ffmpeg: String,
    /// "game_ready" ou "studio".
    pub driver_branch: String,
    /// "auto", "dgpu" (carte graphique) ou "igpu" (puce intégrée AMD/Intel).
    pub encode_chip: String,
    /// Index de sortie DXGI pour ddagrab.
    pub monitor: u32,
    /// "off", "16:9" ou "16:10".
    pub stretch: String,
    pub desktop_capture: bool,
    pub buffer_dir: PathBuf,
    /// "hidden", "hotkey" ou "always".
    pub overlay_mode: String,
    pub key_overlay: String,
    /// Interrupteur général : faux = aucune capture, aucun encodage, aucun son capté, buffer vidé.
    pub clipping: bool,
    /// Raccourci qui active / désactive le clipping.
    pub key_clipping: String,
    /// Marque-page : note le moment (trait sur la barre de temps du clip ou du REC qui le contient).
    #[serde(default = "default_key_mark")]
    pub key_mark: String,
    pub overlay_items: Vec<String>,
    /// Mesures de l'overlay accompagnées d'une courbe des 15 dernières secondes.
    pub overlay_graphs: Vec<String>,
    /// "tl", "tc", "tr", "bl", "bc" ou "br" (haut / bas, puis gauche / milieu / droite).
    pub overlay_corner: String,
    /// "s", "m" ou "l".
    pub overlay_size: String,
    /// 0.0 à 1.0.
    pub overlay_opacity: f32,
    /// Mise à jour des statistiques de l'overlay, en ms (250, 500, 1000 ou 2000).
    pub overlay_refresh_ms: u32,
    /// Cartes graphiques affichées par l'overlay (noms complets, une ou plusieurs) ; vide = la carte NVIDIA.
    pub overlay_gpus: Vec<String>,
    /// Animation et son du trombone à l'ouverture de la fenêtre.
    pub intro: bool,
    /// Sons de confirmation : début et fin de REC, clip enregistré, erreur.
    pub sounds: bool,
    /// Au lancement, demander à GitHub s'il existe une version plus récente (une requête).
    pub update_check: bool,
    /// Vidéos supprimées définitivement (sans Corbeille).
    pub delete_permanent: bool,
    /// Demander confirmation avant de supprimer une vidéo (« Ne plus me demander » le désactive).
    pub delete_confirm: bool,
    /// Réduction de bruit du micro (RNNoise).
    pub mic_denoise: bool,
    /// Lancement via la tâche planifiée « Clipper (administrateur) » : admin sans demande UAC.
    pub admin_mode: bool,
    /// Bouton « – » : la fenêtre va dans la zone de notification (près de l'horloge) au lieu de la barre des tâches.
    pub minimize_to_tray: bool,
    /// Expérimental : kills de Valorant repérés sur l'image des clips (traits rouges, moments forts).
    pub experimental_kills: bool,
    /// Expérimental : « Pour Discord » et « Vertical » ne gardent que les moments forts (coupures entre eux).
    pub exp_discord_kills: bool,
    pub exp_vertical_kills: bool,
    /// Partage volontaire des extraits de détection (80x80 en gris, sans image du jeu ni son) pour améliorer
    /// le détecteur de kills. None : pas encore demandé (question à la première ouverture).
    pub share_detection: Option<bool>,
    /// Version où la question du partage a été posée : sans « oui », elle revient à chaque mise à jour.
    pub share_asked: String,
}

impl Default for Config {
    fn default() -> Self {
        let videos = std::env::var_os("USERPROFILE")
            .map(|p| PathBuf::from(p).join("Videos"))
            .unwrap_or_else(|| PathBuf::from("."));
        Self {
            buffer_secs: 180,
            clip: Quality { height: 1080, fps: 60 },
            encoder: "h264_nvenc".into(),
            quality: 1.0,
            profile: "perf".into(),
            container: "mp4".into(),
            audio_mode: "mixed".into(),
            audio_tracks: vec!["mix".into()],
            out_device: None,
            mic_device: None,
            game_volume: 1.0,
            mic_volume: 1.0,
            mic_boost_db: 0.0,
            mic_muted: false,
            key_clip: "Alt+KeyX".into(),
            key_rec: "Alt+KeyR".into(),
            key_bar: "Alt+KeyZ".into(),
            out_dir: videos.join("Clipper"),
            ffmpeg: "ffmpeg".into(),
            driver_branch: "game_ready".into(),
            encode_chip: "auto".into(),
            monitor: 0,
            stretch: "off".into(),
            desktop_capture: true,
            buffer_dir: std::env::temp_dir().join("Clipper").join("buf"),
            overlay_mode: "hotkey".into(),
            key_overlay: "Alt+KeyF".into(),
            clipping: true,
            key_clipping: "Alt+Shift+KeyX".into(),
            key_mark: default_key_mark(),
            overlay_items: vec!["fps".into(), "frametime".into(), "cpu".into(), "gpu".into()],
            overlay_graphs: vec![],
            overlay_corner: "tl".into(),
            overlay_size: "m".into(),
            overlay_opacity: 0.7,
            overlay_refresh_ms: 250,
            overlay_gpus: vec![],
            intro: true,
            sounds: true,
            update_check: true,
            delete_permanent: false,
            delete_confirm: true,
            mic_denoise: false,
            admin_mode: false,
            minimize_to_tray: true,
            experimental_kills: false,
            exp_discord_kills: false,
            exp_vertical_kills: false,
            share_detection: None,
            share_asked: String::new(),
        }
    }
}

/// %APPDATA%\Clipper, demandé à Windows (dossier connu du compte) plutôt qu'à la variable d'environnement :
/// lancé par la tâche planifiée (mode administrateur), Clipper ne trouvait pas ce dossier par la variable,
/// d'où réglages, journal et miniatures introuvables.
pub fn dir() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        use windows_sys::Win32::UI::Shell::{FOLDERID_RoamingAppData, SHGetKnownFolderPath};
        let mut p: windows_sys::core::PWSTR = std::ptr::null_mut();
        let known = unsafe {
            if SHGetKnownFolderPath(&FOLDERID_RoamingAppData, 0, std::ptr::null_mut(), &mut p) == 0 && !p.is_null() {
                let n = (0..).take_while(|&i| *p.add(i) != 0).count();
                Some(PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(p, n))))
            } else {
                None
            }
        };
        known.or_else(|| std::env::var_os("APPDATA").map(PathBuf::from)).unwrap_or_default().join("Clipper")
    })
    .clone()
}

impl Config {
    /// Fichier absent ou illisible : valeurs par défaut (jamais de panic au démarrage).
    pub fn load() -> Self {
        std::fs::read_to_string(dir().join("config.json")).ok().map_or_else(Self::default, |s| Self::parse(&s))
    }

    /// JSON illisible : valeurs par défaut. Ancien `audio_mode` sans `audio_tracks` : converti.
    fn parse(s: &str) -> Self {
        // BOM UTF-8 en tête (fichier réenregistré par le Bloc-notes ou PowerShell) : ignoré, sinon le JSON était
        // refusé et tous les réglages repartaient aux valeurs par défaut.
        let s = s.trim_start_matches('﻿');
        let Ok(v) = serde_json::from_str::<serde_json::Value>(s) else { return Self::default() };
        let mut c: Self = serde_json::from_value(v.clone()).unwrap_or_default();
        if v.get("audio_tracks").is_none() {
            c.audio_tracks = match c.audio_mode.as_str() {
                "none" => vec![],
                "split" => vec!["game".into(), "mic".into()],
                _ => vec!["mix".into()],
            };
        }
        c
    }

    pub fn save(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(dir())?;
        let tmp = dir().join("config.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, dir().join("config.json"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_json_keeps_defaults() {
        let c: Config = serde_json::from_str(r#"{"buffer_secs":60,"container":"mkv"}"#).unwrap();
        assert_eq!(c.buffer_secs, 60);
        assert_eq!(c.container, "mkv");
        assert_eq!(c.clip, Quality { height: 1080, fps: 60 });
    }

    #[test]
    fn old_audio_mode_becomes_tracks() {
        assert_eq!(Config::parse(r#"{"audio_mode":"split"}"#).audio_tracks, ["game", "mic"]);
        assert!(Config::parse(r#"{"audio_mode":"none"}"#).audio_tracks.is_empty());
        assert_eq!(Config::parse(r#"{"audio_mode":"split","audio_tracks":["mix","mic"]}"#).audio_tracks, ["mix", "mic"]);
        assert_eq!(Config::parse("pas du json").audio_tracks, ["mix"]);
        assert_eq!(Config::parse("﻿{\"buffer_secs\":60}").buffer_secs, 60);
    }
}

fn default_key_mark() -> String {
    "Alt+KeyM".into()
}
