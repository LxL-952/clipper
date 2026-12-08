//! Lecteur vidéo natif : ffmpeg décode le clip (H.264, HEVC, AV1, MP4 / MKV / MOV, sans extension Windows
//! ni copie de lecture) et envoie des images brutes déjà à la taille du lecteur dans un tube ; le son part
//! d'un second ffmpeg vers WASAPI. Pause, saut, vitesse : les deux ffmpeg sont relancés à la position voulue.
//!
//! Deux sortes de décodage :
//! - image fixe (ouverture d'un clip, saut, glissement sur la barre) : décodage logiciel d'une seule image,
//!   la plus rapide à sortir (80 à 130 ms). Une seule à la fois : pendant un glissement, la suivante part
//!   dès que la précédente est affichée, vers le dernier point demandé (avant, chaque nouvelle position
//!   tuait la précédente avant qu'elle ait fini : aucune image pendant tout le geste) ;
//! - lecture : décodage et mise à l'échelle par le processeur (voir `spawn`).
use crate::gfx::{Canvas, R};
use std::ffi::OsString;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// Le processus de Clipper tourne sous la normale (le jeu passe avant) et ses enfants en héritent : le
// décodage du lecteur, lui, sert l'utilisateur qui regarde, il garde la priorité normale (Priority::Normal).
/// Cadence des images envoyées par ffmpeg pendant la lecture (clips à 30 ou 60 images/s).
const PLAY_FPS: f64 = 60.0;
/// Fondu de la miniature vers la 1re vraie image d'un clip (la miniature est prise à 1 s, en 320 px :
/// sans fondu, l'image « sautait » à l'arrivée de la vidéo).
/// 160 ms avant : avec ~75 ms de décodage, le clic sur un clip semblait mettre 0,3 s à répondre.
const FADE: Duration = Duration::from_millis(70);

/// Options d'ouverture de ffmpeg : analyse minimale du fichier (MP4, MKV, MOV décrivent leurs pistes dans
/// leur en-tête). Mesuré : 1re image après un saut 384 -> 173 ms, son 556 -> 104 ms.
const PROBE: [&str; 4] = ["-analyzeduration", "0", "-probesize", "32768"];
/// Test : son retardé de tant de ms (vérifie le recalage du son sur l'image).
#[cfg(test)]
pub static AUDIO_DELAY_MS: AtomicU64 = AtomicU64::new(0);

/// Ce que `Player` doit faire après un geste ou à un dessin, décidé par `Transport`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// Arrêter la lecture en cours (images et son).
    Kill,
    /// Nouveau point visé : les images de l'ancien point sont ignorées, et la position reste figée jusqu'à la
    /// première image du prochain lancement.
    Aim,
    /// Décoder une seule image au point donné.
    Still(f64),
    /// (Re)lancer la lecture depuis `base`.
    Play,
}

/// État de lecture (lecture, pause, saut, glissement, vitesse), sans processus ni fil : testé seul. `Player`
/// fait les actions rendues (ffmpeg, fils, horloge des images).
pub struct Transport {
    pub playing: bool,
    /// Position au dernier lancement ou à l'arrêt, en secondes.
    pub base: f64,
    pub rate: f32,
    pub dur: f64,
    /// Glissement en cours sur la barre de temps.
    pub scrubbing: bool,
    /// Prochaine image fixe demandée : seul le dernier point compte.
    want: Option<f64>,
    /// Lecture à relancer (saut, vitesse, taille) : regroupé, un lancement toutes les 120 ms au plus.
    dirty: bool,
    last_spawn: Instant,
}

impl Transport {
    fn new() -> Self {
        Transport { playing: false, base: 0.0, rate: 1.0, dur: 0.0, scrubbing: false, want: None, dirty: false, last_spawn: Instant::now() }
    }

    /// Clip fermé ou changé : plus rien en cours.
    fn stop(&mut self) {
        (self.playing, self.dirty, self.scrubbing, self.want) = (false, false, false, None);
    }

    /// Clip ouvert, durée `dur`. À l'arrêt : sa première image ; en lecture : lancée au prochain `tick`
    /// (après le `set_size` du dessin, à la bonne taille du premier coup).
    fn open(&mut self, dur: f64, play: bool, now: Instant) {
        self.stop();
        (self.dur, self.base) = (dur, 0.0);
        if play {
            (self.playing, self.dirty, self.last_spawn) = (true, true, now - Duration::from_secs(1));
        } else {
            self.want = Some(0.0);
        }
    }

    fn play_now(&mut self, now: Instant) -> Act {
        (self.dirty, self.last_spawn) = (false, now);
        Act::Play
    }

    /// Lecture / pause. `pos` : position affichée ; `has_frame` : une image est déjà à l'écran.
    fn toggle(&mut self, pos: f64, has_frame: bool, now: Instant) -> Vec<Act> {
        if self.playing {
            // Pause : on garde l'image affichée et on arrête ffmpeg, sans redécoder une image fixe (elle
            // tombait un peu à côté : l'image sautait en arrière puis revenait).
            (self.base, self.playing, self.dirty) = (pos, false, false);
            // Pause avant la 1re image (clic juste après l'ouverture) : une image fixe, sinon seule la
            // miniature restait.
            if !has_frame {
                self.want = Some(self.base);
            }
            return vec![Act::Kill];
        }
        let mut acts = vec![];
        if self.dur > 0.0 && self.base >= self.dur - 0.05 {
            self.base = 0.0; // fin atteinte : on repart du début
            acts.push(Act::Aim);
        }
        self.playing = true;
        if !self.scrubbing {
            acts.push(self.play_now(now));
        }
        acts
    }

    /// Saut à `t` : image fixe au point visé tout de suite, lecture relancée (regroupée) si elle était en cours.
    fn seek(&mut self, t: f64) -> Vec<Act> {
        self.base = t.clamp(0.0, self.dur.max(0.0));
        self.want = Some(self.base);
        if self.playing {
            self.dirty = true;
            // Plus aucune image de l'ancien point (sinon l'image repartait en arrière).
            return vec![Act::Aim, Act::Kill];
        }
        vec![Act::Aim]
    }

    /// Glissement : images fixes seules (sans son, sans lecture) jusqu'au lâcher.
    fn scrub(&mut self, t: f64) -> Vec<Act> {
        self.scrubbing = true;
        let acts = self.seek(t);
        self.dirty = false;
        acts
    }

    /// Lâcher : la lecture (si elle était en cours) reprend au point lâché, sans attendre les 120 ms.
    fn scrub_end(&mut self, now: Instant) {
        self.scrubbing = false;
        if self.playing {
            (self.dirty, self.last_spawn) = (true, now - Duration::from_secs(1));
        }
    }

    fn set_rate(&mut self, pos: f64, rate: f32) {
        (self.base, self.rate, self.dirty) = (pos, rate, self.playing);
    }

    /// Taille d'image changée : lecture relancée, ou image fixe refaite à la nouvelle taille.
    fn resized(&mut self, pos: f64) {
        self.base = pos;
        if self.playing {
            self.dirty = true;
        } else {
            self.want = Some(self.base);
        }
    }

    /// À chaque dessin. `ended` : la lecture a sorti sa dernière image ; `failed` : aucune image loin de la
    /// fin ; `still_free` : une image fixe de plus peut être lancée.
    fn tick(&mut self, ended: bool, failed: bool, still_free: bool, now: Instant) -> Vec<Act> {
        let mut acts = vec![];
        if ended && self.playing {
            (self.playing, self.base) = (false, self.dur);
        }
        if failed && self.playing {
            // Aucune image : arrêt sur place (avant, le lecteur sautait à la fin comme si le clip était fini).
            // L'arrêt coupe aussi le son, qui attendait la première image.
            self.playing = false;
            acts.push(Act::Kill);
        }
        if still_free {
            if let Some(t) = self.want.take() {
                acts.push(Act::Still(t));
            }
        }
        if self.dirty && !self.playing {
            self.dirty = false;
        }
        if self.dirty && !self.scrubbing && now.duration_since(self.last_spawn) > Duration::from_millis(120) {
            acts.push(self.play_now(now));
        }
        acts
    }

    /// Quelque chose reste à faire ou à montrer : redessiner bientôt.
    fn busy(&self) -> bool {
        self.dirty || self.playing || self.want.is_some()
    }
}

struct Frame {
    w: u32,
    h: u32,
    data: Vec<u8>,
    /// Image venue de la lecture (et non d'une image fixe), pour le point visé n° `epoch`.
    play: bool,
    epoch: u64,
}

pub struct Player {
    ffmpeg: String,
    /// Demande un nouveau dessin de la fenêtre (image arrivée, fin de lecture).
    wake: Arc<dyn Fn() + Send + Sync>,
    pub file: Option<PathBuf>,
    /// Lecture, pause, position, vitesse, durée (état pur, testé).
    pub t: Transport,
    audio_tracks: usize,
    pub vol: f32,
    pub muted: bool,
    gain: Arc<AtomicU32>,
    /// Instant où la première image du lancement en cours est arrivée : le son attend cet instant pour
    /// partir, et la position n'avance qu'à partir de lui (son et image calés).
    t0: Arc<Mutex<Option<Instant>>>,
    /// Taille d'image demandée à ffmpeg (pixels physiques, paire).
    size: (u32, u32),
    /// Numéro de lancement : les fils d'un ancien lancement s'arrêtent d'eux-mêmes.
    run: Arc<AtomicU64>,
    /// Numéro du clip ouvert : une image fixe d'un clip refermé n'est jamais affichée.
    opened: Arc<AtomicU64>,
    /// Numéro du point visé (ouverture, saut) : une image fixe arrivée après les premières images de la
    /// lecture au même point est ignorée (pas de retour en arrière).
    epoch: Arc<AtomicU64>,
    frame: Arc<Mutex<Option<Frame>>>,
    /// Arrivée de la première image du clip ouvert (fondu depuis la miniature).
    shown: Arc<Mutex<Option<Instant>>>,
    ended: Arc<AtomicBool>,
    /// La lecture n'a sorti aucune image loin de la fin (fichier abîmé, ffmpeg en échec).
    failed: Arc<AtomicBool>,
    kids: Vec<Child>,
    /// ffmpeg arrêtés pas encore sortis : attendus par `close` (fichier à libérer), sinon relevés au prochain
    /// arrêt. Propres à ce lecteur : la barre et la fenêtre ne s'attendent plus l'une l'autre.
    dying: Vec<Child>,
    /// Images fixes en cours de décodage (`STILLS` au plus, lancées à `STILL_GAP` d'écart), chacune avec sa
    /// fin, signalée par son fil (un drapeau par image : celui d'une image tuée ne marque pas les autres).
    still: Vec<(Child, Instant, Arc<AtomicBool>)>,
    /// Numéro de la dernière image fixe lancée, et de la plus récente affichée : une image fixe partie plus tôt
    /// mais finie plus tard est ignorée (l'image ne recule pas pendant un glissement).
    still_seq: u64,
    still_shown: Arc<AtomicU64>,
}

/// Images fixes décodées en même temps. Une image coûte ~170 ms (surtout le lancement de ffmpeg et le
/// décodage depuis l'image clé) : une à la fois, un glissement ne montrait que ~6 images par seconde.
/// Deux, et pas plus : la barre Alt+Z s'en sert aussi pendant un jeu.
const STILLS: usize = 2;
const STILL_GAP: Duration = Duration::from_millis(80);

impl Player {
    pub fn new(ffmpeg: &str, wake: Arc<dyn Fn() + Send + Sync>) -> Player {
        Player {
            ffmpeg: ffmpeg.into(),
            wake,
            file: None,
            t: Transport::new(),
            audio_tracks: 0,
            vol: 1.0,
            muted: false,
            gain: Arc::new(AtomicU32::new(1f32.to_bits())),
            t0: Arc::new(Mutex::new(None)),
            size: (640, 360),
            run: Arc::new(AtomicU64::new(0)),
            opened: Arc::new(AtomicU64::new(0)),
            epoch: Arc::new(AtomicU64::new(0)),
            frame: Arc::new(Mutex::new(None)),
            shown: Arc::new(Mutex::new(None)),
            ended: Arc::new(AtomicBool::new(false)),
            failed: Arc::new(AtomicBool::new(false)),
            kids: vec![],
            dying: vec![],
            still: vec![],
            still_seq: 0,
            still_shown: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Ouvre un clip, à l'arrêt sur sa première image. `audio_tracks` : pistes à mélanger (0 = muet).
    pub fn open(&mut self, file: &Path, dur: f64, audio_tracks: usize) {
        self.reset();
        (self.file, self.audio_tracks) = (Some(file.to_path_buf()), audio_tracks);
        self.t.open(dur, false, Instant::now());
        self.tick(); // image fixe lancée tout de suite, sans attendre le prochain dessin
    }

    /// Ouvre un clip et le lit tout de suite (barre). Pas d'image fixe : elle décodait en même temps que la
    /// lecture (deux ffmpeg pour la même première image) ; la miniature est montrée en attendant.
    pub fn open_playing(&mut self, file: &Path, dur: f64, audio_tracks: usize) {
        self.reset();
        (self.file, self.audio_tracks) = (Some(file.to_path_buf()), audio_tracks);
        // Lancée au prochain `tick`, après le `set_size` du dessin : à la bonne taille du premier coup (avant,
        // le 1er clip ouvert partait en 640x360 puis était relancé 120 ms plus tard).
        self.t.open(dur, true, Instant::now());
        *self.t0.lock().unwrap() = None;
    }

    /// Ferme le clip et libère l'image (onglet quitté, barre fermée, vidéo supprimée).
    pub fn close(&mut self) {
        self.reset();
        self.file = None;
        // Fichier libéré avant de rendre la main : la fenêtre peut supprimer ou renommer le clip juste après
        // (Windows refuse tant qu'un ffmpeg le tient ouvert). Seule attente du lecteur dans le fil de la fenêtre.
        for mut k in std::mem::take(&mut self.dying) {
            let _ = k.wait();
        }
    }

    fn reset(&mut self) {
        self.kill();
        self.kill_still();
        self.opened.fetch_add(1, Ordering::Relaxed);
        self.epoch.fetch_add(1, Ordering::Relaxed);
        self.t.stop();
        *self.frame.lock().unwrap() = None;
        *self.shown.lock().unwrap() = None;
    }

    #[cfg(test)]
    pub fn has_frame(&self) -> bool {
        self.frame.lock().unwrap().is_some()
    }

    /// Position de lecture, en secondes.
    pub fn pos(&self) -> f64 {
        let p = match (self.t.playing, *self.t0.lock().unwrap()) {
            (true, Some(t)) => self.t.base + t.elapsed().as_secs_f64() * self.t.rate as f64,
            _ => self.t.base,
        };
        p.clamp(0.0, self.t.dur.max(0.0))
    }

    pub fn toggle(&mut self) {
        if self.file.is_none() {
            return;
        }
        let has_frame = self.frame.lock().unwrap().is_some();
        let acts = self.t.toggle(self.pos(), has_frame, Instant::now());
        self.act(acts);
    }

    pub fn pause(&mut self) {
        if self.t.playing {
            self.toggle();
        }
    }

    /// Saute à `t` secondes. La barre montre le point visé tout de suite ; une image fixe y est décodée
    /// (~100 ms), puis la lecture reprend si elle était en cours. Sauts rapprochés : seul le dernier compte.
    pub fn seek(&mut self, t: f64) {
        let acts = self.t.seek(t);
        self.act(acts);
    }

    /// Glissement sur la barre de temps : images fixes seules (sans son, sans lecture) jusqu'au lâcher.
    pub fn scrub(&mut self, t: f64) {
        let acts = self.t.scrub(t);
        self.act(acts);
    }

    /// Fin du glissement : la lecture (si elle était en cours) reprend au point lâché, sans attendre.
    pub fn scrub_end(&mut self) {
        self.t.scrub_end(Instant::now());
    }

    pub fn set_rate(&mut self, rate: f32) {
        let pos = self.pos();
        self.t.set_rate(pos, rate);
    }

    pub fn set_volume(&mut self, vol: f32, muted: bool) {
        (self.vol, self.muted) = (vol.clamp(0.0, 1.0), muted);
        self.gain.store(if muted { 0.0 } else { self.vol }.to_bits(), Ordering::Relaxed);
    }

    /// Taille du lecteur en pixels physiques : ffmpeg livre des images à cette taille exacte.
    pub fn set_size(&mut self, w: f32, h: f32) {
        // Au plus 1920x1080 par le tube (plein écran sur un grand écran : l'image est agrandie à l'affichage).
        let k = (1920.0 / w).min(1080.0 / h).min(1.0);
        let s = (((w * k) as u32).max(16) & !1, ((h * k) as u32).max(16) & !1);
        if s != self.size {
            self.size = s;
            if self.file.is_some() {
                let pos = self.pos();
                self.t.resized(pos);
            }
        }
    }

    /// Opacité de l'image vidéo pendant le fondu depuis la miniature (1 : fondu fini ou sans objet).
    pub fn fade(&self) -> f32 {
        self.shown.lock().unwrap().map_or(1.0, |t| (t.elapsed().as_secs_f32() / FADE.as_secs_f32()).min(1.0))
    }

    /// À appeler à chaque dessin : lance les changements en attente, détecte la fin. Vrai : redessiner bientôt.
    pub fn tick(&mut self) -> bool {
        let (ended, failed) = (self.ended.swap(false, Ordering::Relaxed), self.failed.swap(false, Ordering::Relaxed));
        if failed && self.t.playing {
            crate::log("lecteur : aucune image décodée, lecture arrêtée");
        }
        // Images fixes finies (ou bloquées plus de 2 s) : place aux suivantes, vers le dernier point demandé.
        let (over, live): (Vec<_>, Vec<_>) = std::mem::take(&mut self.still).into_iter().partition(|(_, t, done)| done.load(Ordering::Relaxed) || t.elapsed() > Duration::from_secs(2));
        self.still = live;
        self.reap(over.into_iter().map(|(k, _, _)| k).collect());
        let free = self.still.len() < STILLS && self.still.last().is_none_or(|(_, t, _)| t.elapsed() >= STILL_GAP);
        let acts = self.t.tick(ended, failed, free, Instant::now());
        self.act(acts);
        self.t.busy() || !self.still.is_empty() || self.fade() < 1.0
    }

    /// Fait les actions décidées par `Transport`.
    fn act(&mut self, acts: Vec<Act>) {
        for a in acts {
            match a {
                Act::Kill => self.kill(),
                Act::Aim => {
                    *self.t0.lock().unwrap() = None;
                    self.epoch.fetch_add(1, Ordering::Relaxed);
                }
                Act::Still(t) => self.spawn_still(t),
                Act::Play => self.spawn(),
            }
        }
    }

    fn kill(&mut self) {
        self.run.fetch_add(1, Ordering::Relaxed);
        let kids = std::mem::take(&mut self.kids);
        self.reap(kids);
    }

    fn kill_still(&mut self) {
        let kids = std::mem::take(&mut self.still).into_iter().map(|(k, _, _)| k).collect();
        self.reap(kids);
    }

    /// Arrête des ffmpeg du lecteur. L'arrêt est demandé tout de suite ; la fin n'est attendue que par
    /// `close`. Avant, chaque saut figeait la fenêtre ~70 ms et chaque pause ~45 ms. Leurs images déjà en
    /// route sont ignorées : `run` et `epoch` ont changé.
    fn reap(&mut self, mut kids: Vec<Child>) {
        if kids.is_empty() {
            return;
        }
        kids.iter_mut().for_each(|k| drop(k.kill()));
        self.dying.retain_mut(|k| !matches!(k.try_wait(), Ok(Some(_))));
        self.dying.extend(kids);
    }

    /// Une seule image au point `t`, décodée par le processeur (sortie la plus rapide).
    fn spawn_still(&mut self, t: f64) {
        let Some(file) = self.file.clone() else { return };
        let (w, h) = self.size;
        let Ok(mut child) = command(&self.ffmpeg, still_args(&file, t, self.size)).spawn() else { return };
        let done = Arc::new(AtomicBool::new(false));
        self.still_seq += 1;
        if let Some(mut out) = child.stdout.take() {
            let (frame, shown, wake, done) = (self.frame.clone(), self.shown.clone(), self.wake.clone(), done.clone());
            let (opened, epoch, newest, seq) = (self.opened.clone(), self.epoch.clone(), self.still_shown.clone(), self.still_seq);
            let my_open = opened.load(Ordering::Relaxed);
            std::thread::spawn(move || {
                let mut buf = vec![0u8; (w * h * 4) as usize];
                if out.read_exact(&mut buf).is_ok() {
                    let mut f = frame.lock().unwrap();
                    let now = epoch.load(Ordering::Relaxed);
                    // Clip refermé (vérifié sous le verrou), point déjà montré par la lecture, ou image fixe plus
                    // récente déjà affichée : image ignorée.
                    if opened.load(Ordering::Relaxed) == my_open && !f.as_ref().is_some_and(|f| f.play && f.epoch == now) && newest.fetch_max(seq, Ordering::Relaxed) < seq {
                        if f.is_none() {
                            *shown.lock().unwrap() = Some(Instant::now());
                        }
                        *f = Some(Frame { w, h, data: buf, play: false, epoch: now });
                    }
                }
                done.store(true, Ordering::Relaxed);
                wake();
            });
        }
        self.still.push((child, Instant::now(), done));
    }

    /// (Re)lance la lecture à la position `base` : images au rythme du clip, et le son.
    fn spawn(&mut self) {
        self.kill();
        self.ended.store(false, Ordering::Relaxed);
        *self.t0.lock().unwrap() = None;
        let Some(file) = self.file.clone() else { return };
        let run = self.run.load(Ordering::Relaxed);
        let (w, h) = self.size;
        let step = Duration::from_secs_f64(1.0 / (PLAY_FPS * self.t.rate.max(0.1) as f64));
        if let Ok(mut child) = command(&self.ffmpeg, video_args(&file, self.t.base, self.size)).spawn() {
            if let Some(mut out) = child.stdout.take() {
                let (cur, frame, ended, wake, t0) = (self.run.clone(), self.frame.clone(), self.ended.clone(), self.wake.clone(), self.t0.clone());
                let (shown, failed, epoch) = (self.shown.clone(), self.failed.clone(), self.epoch.load(Ordering::Relaxed));
                // 0 image à moins de 0,5 s de la fin : fin normale, pas un échec.
                let near_end = self.t.dur > 0.0 && self.t.base > self.t.dur - 0.5;
                std::thread::spawn(move || {
                    let mut buf = vec![0u8; (w * h * 4) as usize];
                    let (mut i, mut dropped, mut streak) = (0u32, 0u32, 0u32);
                    while out.read_exact(&mut buf).is_ok() {
                        if cur.load(Ordering::Relaxed) != run {
                            break;
                        }
                        // Image n à t0 + n images : la première fixe t0 (et libère le son).
                        let start = *t0.lock().unwrap().get_or_insert_with(Instant::now);
                        let due = start + step * i;
                        i += 1;
                        if let Some(wait) = due.checked_duration_since(Instant::now()) {
                            std::thread::sleep(wait);
                        } else if Instant::now() > due + step && streak < 5 {
                            // Plus d'une image de retard (processeur pris, jeu en cours) : image sautée pour
                            // rattraper l'horloge. Avant, l'image prenait du retard sur le son sans le rattraper.
                            // 5 de suite au plus : un décodage trop lent montre encore une image sur six.
                            (dropped, streak) = (dropped + 1, streak + 1);
                            continue;
                        }
                        streak = 0;
                        let mut f = frame.lock().unwrap();
                        // Vérifié sous le verrou : `reset` change de numéro avant de vider l'image, une image
                        // de l'ancien clip ne peut plus arriver juste après le changement de clip.
                        if cur.load(Ordering::Relaxed) != run {
                            break;
                        }
                        if f.is_none() {
                            *shown.lock().unwrap() = Some(Instant::now());
                        }
                        match f.as_mut().filter(|f| f.w == w && f.h == h) {
                            Some(f) => {
                                f.data.copy_from_slice(&buf);
                                (f.play, f.epoch) = (true, epoch);
                            }
                            None => *f = Some(Frame { w, h, data: buf.clone(), play: true, epoch }),
                        }
                        drop(f);
                        wake();
                    }
                    if dropped > 0 {
                        crate::log(&format!("lecteur : {dropped} image(s) sautée(s) sur {i} pour rester calé sur le son"));
                    }
                    if cur.load(Ordering::Relaxed) == run {
                        if i == 0 && !near_end { &failed } else { &ended }.store(true, Ordering::Relaxed);
                        wake();
                    }
                });
            }
            self.kids.push(child);
        }
        if self.audio_tracks > 0 {
            self.spawn_audio(&file, run);
        }
    }

    fn spawn_audio(&mut self, file: &Path, run: u64) {
        let Ok(mut child) = command(&self.ffmpeg, audio_args(file, self.t.base, self.audio_tracks, self.t.rate)).spawn() else { return };
        if let Some(out) = child.stdout.take() {
            let (cur, gain, t0) = (self.run.clone(), self.gain.clone(), self.t0.clone());
            std::thread::spawn(move || {
                #[cfg(test)]
                std::thread::sleep(Duration::from_millis(AUDIO_DELAY_MS.load(Ordering::Relaxed)));
                let _ = play_pcm(out, &cur, run, &gain, &t0);
            });
        }
        self.kids.push(child);
    }

    /// Image à 1 s de `file`, décodée à `w` x `h` pixels (BGRA), recadrée pour remplir : fond de l'accueil, net
    /// à toutes les tailles (la miniature de 640 px, agrandie en plein écran, était floue). Prête : fenêtre réveillée.
    pub fn poster(&self, file: &Path, (w, h): (u32, u32)) -> Arc<Mutex<Option<Vec<u8>>>> {
        let out = Arc::new(Mutex::new(None));
        let vf = format!("scale=iw*sar:ih,setsar=1,scale={w}:{h}:force_original_aspect_ratio=increase:flags=lanczos,crop={w}:{h},format=bgra");
        let mut a = head(1.0);
        a.push(file.into());
        a.extend(["-map", "0:v:0", "-an", "-sn", "-frames:v", "1", "-vf", vf.as_str(), "-f", "rawvideo", "-"].map(OsString::from));
        if let Ok(mut child) = command(&self.ffmpeg, a).spawn() {
            let (slot, wake) = (out.clone(), self.wake.clone());
            std::thread::spawn(move || {
                let mut buf = vec![0u8; (w * h * 4) as usize];
                let ok = child.stdout.take().is_some_and(|mut o| o.read_exact(&mut buf).is_ok());
                let _ = child.wait();
                if ok {
                    *slot.lock().unwrap() = Some(buf);
                    wake();
                }
            });
        }
        out
    }

    /// Dessine l'image en cours dans `dst`, avec l'opacité `alpha` (fondu d'arrivée). Faux : pas encore d'image.
    /// ffmpeg livre l'image à la taille du lecteur : elle est recopiée telle quelle (aucun filtrage).
    /// Taille différente (changement en cours, plein écran sur grand écran) : mise à l'échelle.
    pub fn draw(&self, c: &mut Canvas, dst: R, alpha: f32) -> bool {
        let f = self.frame.lock().unwrap();
        let Some(f) = f.as_ref() else { return false };
        let (pw, ph) = ((dst.w * c.s).round() as i64, (dst.h * c.s).round() as i64);
        if (f.w as i64 - pw).abs() <= 2 && (f.h as i64 - ph).abs() <= 2 {
            if alpha < 1.0 {
                c.blit_alpha(&f.data, f.w, f.h, dst.x, dst.y, alpha);
            } else {
                c.blit(&f.data, f.w, f.h, dst.x, dst.y);
            }
            return true;
        }
        // Plein écran (image limitée à 1920x1080 par le tube) : agrandie sans filtrage, bandes noires déjà
        // dans l'image. Les coins arrondis du cadre sont repeints par l'appelant.
        c.blit_scaled(&f.data, f.w, f.h, dst);
        true
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.kill();
        self.kill_still();
    }
}

/// ffmpeg du lecteur : sans fenêtre, priorité normale (voir en haut), images ou son sur la sortie standard.
fn command(ffmpeg: &str, args: Vec<OsString>) -> Command {
    let mut c = Command::new(ffmpeg);
    c.creation_flags(crate::proc::hidden(crate::proc::Priority::Normal)).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    c
}

/// Début commun : silencieux, analyse minimale (`PROBE`), saut rapide à `t` avant l'ouverture.
fn head(t: f64) -> Vec<OsString> {
    let mut a: Vec<OsString> = ["-hide_banner", "-loglevel", "error"].into_iter().chain(PROBE).map(Into::into).collect();
    a.extend(["-ss".into(), format!("{t:.3}").into(), "-i".into()]);
    a
}

/// Filtre commun : image entière dans le cadre, bandes noires autour si le format diffère.
/// Réduction à la taille du lecteur selon le ratio d'affichage (`sar`) : un clip étiré 1280x960 déclaré 16:9
/// s'affiche en 16:9, comme dans les autres lecteurs (avant : en 4:3 entre deux bandes noires).
fn fit((w, h): (u32, u32), flags: &str) -> String {
    format!("scale=w='min({w},{h}*iw*sar/ih)':h='min({h},{w}*ih/(iw*sar))':flags={flags},setsar=1")
}

fn pad((w, h): (u32, u32)) -> String {
    format!("pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,format=bgra")
}

/// Une seule image au point `t`, à la taille du lecteur. Lanczos : réduction la plus nette (bicubique
/// laissait l'aperçu un peu flou).
fn still_args(file: &Path, t: f64, (w, h): (u32, u32)) -> Vec<OsString> {
    let vf = format!("{},{}", fit((w, h), "lanczos+accurate_rnd"), pad((w, h)));
    let mut a = head(t);
    a.push(file.into());
    a.extend(["-map", "0:v:0", "-an", "-sn", "-frames:v", "1", "-vf", vf.as_str(), "-f", "rawvideo", "-"].map(OsString::from));
    a
}

/// Lecture des images à partir de `base`, 60 images/s fixes (cadence du fil de lecture).
/// Pas de -readrate : il réglait aussi le rythme des images décodées avant le point visé (jusqu'à une image
/// clé, 2 s plus tôt), d'où une image très en retard sur le son après un saut. ffmpeg décode au plus vite,
/// le fil de lecture cale chaque image sur l'horloge.
/// Décodage par le processeur, jamais par la carte. Avec un jeu qui pousse la carte à 100 % (The Last of Us
/// Part II, RTX 4060 portable), le décodage cuda du lecteur provoquait des erreurs du pilote NVIDIA
/// (nvlddmkm 153), suivies du plantage du jeu. Aussi plus rapide ici : 1re image 0,17 s contre ~0,9 s pour
/// cuda et 2,2 s pour d3d11va ; ~150 images/s décodées en 1696x954 (~0,5 cœur en lecture).
fn video_args(file: &Path, base: f64, (w, h): (u32, u32)) -> Vec<OsString> {
    // start_time=0 : la 1re image est celle du point visé, comme le 1er échantillon du son (voir audio_args).
    let vf = format!("fps={PLAY_FPS}:start_time=0,{},{}", fit((w, h), "lanczos"), pad((w, h)));
    let mut a = head(base);
    a.push(file.into());
    a.extend(["-map", "0:v:0", "-an", "-sn", "-vf", vf.as_str(), "-f", "rawvideo", "-"].map(OsString::from));
    a
}

/// Son à partir de `base` : les `tracks` pistes mélangées, 48 kHz stéréo f32, à la vitesse `rate`.
fn audio_args(file: &Path, base: f64, tracks: usize, rate: f32) -> Vec<OsString> {
    // atempo accepte 0,5 à 100 : 0,25 = deux fois 0,5.
    let tempo = match rate {
        x if (x - 1.0).abs() < 0.01 => String::new(),
        x if x < 0.5 => ",atempo=0.5,atempo=0.5".into(),
        x => format!(",atempo={x}"),
    };
    let ins: String = (0..tracks).map(|i| format!("[0:a:{i}]")).collect();
    // Sortie brute : les horodatages du fichier sont perdus. Sans async, un son qui commence après l'image, ou
    // qui saute à une jonction de segments (amorce AAC), était lu collé, donc en avance sur l'image, d'un écart
    // variable selon le clip et le point de départ. Ici : silence ajouté ou son coupé dès 10 ms d'écart.
    let fc = format!("{ins}amix=inputs={tracks}:normalize=0,aresample=48000:async=1:min_hard_comp=0.01:first_pts=0{tempo}[a]");
    let mut a = head(base);
    a.push(file.into());
    a.extend(["-filter_complex", fc.as_str(), "-map", "[a]", "-vn", "-sn", "-f", "f32le", "-ar", "48000", "-ac", "2", "-"].map(OsString::from));
    a
}

/// Envoie le son décodé (f32, 48 kHz, stéréo) à la sortie par défaut de Windows, au rythme de la carte son.
/// Le tampon est rempli d'avance, mais la lecture ne démarre qu'avec la première image (`t0`) : sans ça, le
/// son partait avant l'image (démarrage du décodage vidéo, saut jusqu'au point visé).
fn play_pcm(mut out: impl Read, cur: &AtomicU64, run: u64, gain: &AtomicU32, t0: &Mutex<Option<Instant>>) -> Result<(), Box<dyn std::error::Error>> {
    use wasapi::{DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};
    let _ = wasapi::initialize_mta();
    let dev = DeviceEnumerator::new()?.get_default_device(Direction::Render)?;
    let mut client = dev.get_iaudioclient()?;
    let fmt = WaveFormat::new(32, 32, SampleType::Float, 48_000, 2, None);
    // Tampon de 100 ms : assez pour ne pas hacher, assez court pour que pause et saut soient immédiats.
    client.initialize_client(&fmt, Direction::Render, StreamMode::PollingShared { autoconvert: true, buffer_duration_hns: 1_000_000 }, None)?;
    let render = client.get_audiorenderclient()?;
    let mut buf = vec![0u8; 8 * 4800];
    let (mut started, mut written) = (false, false);
    while cur.load(Ordering::Relaxed) == run {
        let first = *t0.lock().unwrap();
        if let (false, Some(t)) = (started, first) {
            if !written {
                // Son prêt après la première image (carte son ou ffmpeg lents à démarrer, souvent après un
                // saut) : ce qui aurait déjà dû être joué est sauté. Avant, le son restait en retard sur
                // l'image jusqu'à la fin du clip.
                // 10 ms lus d'abord : l'attente de ffmpeg compte dans le retard mesuré.
                const C: usize = 480 * 8;
                if out.read_exact(&mut buf[..C]).is_err() {
                    return Ok(());
                }
                let late = t.elapsed().as_secs_f64();
                let mut skip = ((late * 48_000.0) as usize * 8).min(48_000 * 8 * 5);
                if late > 0.02 {
                    crate::log(&format!("lecteur : son prêt {:.0} ms après l'image, recalé", late * 1000.0));
                }
                let mut off = skip.min(C);
                skip -= off;
                while skip > 0 {
                    let n = skip.min(buf.len());
                    if out.read_exact(&mut buf[..n]).is_err() {
                        return Ok(());
                    }
                    skip -= n;
                }
                if off == C {
                    if out.read_exact(&mut buf[..C]).is_err() {
                        return Ok(());
                    }
                    off = 0;
                }
                apply_gain(&mut buf[off..C], gain);
                render.write_to_device(&buf[off..C], None)?;
            }
            client.start_stream()?;
            started = true;
        }
        let free = client.get_available_space_in_frames()? as usize;
        if free < 480 {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        }
        let n = (free * 8).min(buf.len());
        if out.read_exact(&mut buf[..n]).is_err() {
            break; // fin du clip
        }
        apply_gain(&mut buf[..n], gain);
        render.write_to_device(&buf[..n], None)?;
        written = true;
    }
    if started {
        let _ = client.stop_stream();
    }
    Ok(())
}

/// Volume du lecteur appliqué au son décodé (f32).
fn apply_gain(buf: &mut [u8], gain: &AtomicU32) {
    let g = f32::from_bits(gain.load(Ordering::Relaxed));
    if (g - 1.0).abs() > 0.001 {
        for s in buf.chunks_exact_mut(4) {
            let v = f32::from_le_bytes([s[0], s[1], s[2], s[3]]) * g;
            s.copy_from_slice(&v.to_le_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(t: Instant, n: u64) -> Instant {
        t + Duration::from_millis(n)
    }

    #[test]
    fn pause_before_the_first_frame_decodes_a_still() {
        let t0 = Instant::now();
        let mut t = Transport::new();
        t.open(30.0, true, t0);
        assert_eq!(t.tick(false, false, true, ms(t0, 16)), [Act::Play], "lecture lancée au 1er dessin");
        assert_eq!(t.toggle(0.0, false, ms(t0, 40)), [Act::Kill]);
        assert_eq!(t.tick(false, false, true, ms(t0, 56)), [Act::Still(0.0)], "sinon seule la miniature restait");
    }

    #[test]
    fn seek_while_playing_shows_a_still_then_replays_once() {
        let t0 = Instant::now();
        let mut t = Transport::new();
        t.open(30.0, true, t0);
        t.tick(false, false, true, t0);
        assert_eq!(t.seek(12.0), [Act::Aim, Act::Kill]);
        assert_eq!(t.seek(14.0), [Act::Aim, Act::Kill], "sauts rapprochés");
        assert_eq!(t.tick(false, false, true, ms(t0, 50)), [Act::Still(14.0)], "seul le dernier point ; relance pas avant 120 ms");
        assert_eq!(t.tick(false, false, false, ms(t0, 130)), [Act::Play]);
        assert_eq!(t.base, 14.0);
        assert!(t.tick(false, false, true, ms(t0, 400)).is_empty());
    }

    #[test]
    fn scrub_decodes_stills_only_then_release_resumes_at_once() {
        let t0 = Instant::now();
        let mut t = Transport::new();
        t.open(30.0, true, t0);
        t.tick(false, false, true, t0);
        t.scrub(5.0);
        t.scrub(6.0);
        assert_eq!(t.tick(false, false, true, ms(t0, 500)), [Act::Still(6.0)], "pas de lecture pendant le geste");
        t.scrub(7.0);
        assert!(t.tick(false, false, false, ms(t0, 520)).is_empty(), "image fixe en cours : on attend");
        t.scrub_end(ms(t0, 530));
        assert_eq!(t.tick(false, false, true, ms(t0, 531)), [Act::Still(7.0), Act::Play], "reprise au lâcher, sans attendre");
    }

    #[test]
    fn no_frame_stops_in_place_and_end_goes_to_the_end() {
        let t0 = Instant::now();
        let mut t = Transport::new();
        t.open(30.0, true, t0);
        t.tick(false, false, true, t0);
        assert_eq!(t.tick(false, true, true, ms(t0, 300)), [Act::Kill]);
        assert!(!t.playing && t.base == 0.0, "arrêt sur place");
        let mut t = Transport::new();
        t.open(30.0, true, t0);
        t.tick(false, false, true, t0);
        assert!(t.tick(true, false, true, ms(t0, 300)).is_empty());
        assert!(!t.playing && t.base == 30.0);
        assert_eq!(t.toggle(30.0, true, ms(t0, 400)), [Act::Aim, Act::Play], "relu depuis le début");
        assert_eq!(t.base, 0.0);
    }

    #[test]
    fn speed_change_relaunches_only_while_playing() {
        let t0 = Instant::now();
        let mut t = Transport::new();
        t.open(30.0, false, t0);
        t.tick(false, false, true, t0);
        t.set_rate(3.0, 2.0);
        assert!(t.tick(false, false, true, ms(t0, 500)).is_empty(), "à l'arrêt : rien à relancer");
        t.toggle(3.0, true, ms(t0, 600));
        t.set_rate(4.0, 0.5);
        assert_eq!(t.tick(false, false, true, ms(t0, 800)), [Act::Play]);
        assert_eq!((t.base, t.rate), (4.0, 0.5));
    }

    fn line(a: Vec<OsString>) -> String {
        a.iter().map(|x| x.to_string_lossy()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn seek_is_before_the_input_for_a_fast_jump() {
        let f = Path::new(r"C:\clips\a b.mp4");
        for a in [line(still_args(f, 12.3456, (384, 216))), line(video_args(f, 12.3456, (384, 216))), line(audio_args(f, 12.3456, 1, 1.0))] {
            let (ss, i) = (a.find("-ss 12.346").unwrap(), a.find(r"-i C:\clips\a b.mp4").unwrap());
            assert!(ss < i, "{a}");
            assert!(a.contains("-analyzeduration 0 -probesize 32768"), "{a}");
        }
    }

    #[test]
    fn still_is_one_frame_and_playback_is_60_fps_at_the_player_size() {
        let f = Path::new("c.mp4");
        let s = line(still_args(f, 0.0, (594, 334)));
        assert!(s.contains("-frames:v 1") && s.contains("min(594,334*iw*sar/ih)") && s.contains("pad=594:334"), "{s}");
        let v = line(video_args(f, 0.0, (594, 334)));
        assert!(v.contains("fps=60:start_time=0,scale=w='min(594,334*iw*sar/ih)'") && !v.contains("hwaccel") && !v.contains("-frames:v"), "{v}");
    }

    /// Son qui commence 0,5 s après l'image dans le fichier : le lecteur doit sortir 0,5 s de silence avant
    /// lui (avant, il était lu tout de suite, donc 0,5 s en avance sur l'image).
    #[test]
    #[ignore = "lance ffmpeg"]
    fn late_audio_track_stays_late() {
        let dir = std::env::temp_dir().join(format!("clipper-sync-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("late.mp4");
        let ok = Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=black:s=64x64:r=30:d=2", "-itsoffset", "0.5", "-f", "lavfi", "-i", "sine=f=440:d=1.5:r=48000"])
            .args(["-map", "0:v", "-map", "1:a", "-c:v", "libx264", "-c:a", "aac"])
            .arg(&f)
            .status()
            .unwrap();
        assert!(ok.success());
        let out = command("ffmpeg", audio_args(&f, 0.0, 1, 1.0)).output().unwrap().stdout;
        let samples: Vec<f32> = out.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let first = samples.iter().position(|s| s.abs() > 0.01).unwrap() as f64 / 2.0 / 48_000.0;
        let _ = std::fs::remove_dir_all(&dir);
        assert!((first - 0.5).abs() < 0.06, "son entendu à {first:.3} s, attendu 0,5 s");
    }

    #[test]
    fn audio_mixes_every_track_and_follows_the_speed() {
        let f = Path::new("c.mp4");
        let a = line(audio_args(f, 0.0, 3, 1.0));
        assert!(a.contains("[0:a:0][0:a:1][0:a:2]amix=inputs=3:normalize=0,aresample=48000:async=1:min_hard_comp=0.01:first_pts=0[a]"), "{a}");
        assert!(line(audio_args(f, 0.0, 1, 2.0)).contains("first_pts=0,atempo=2[a]"));
        assert!(line(audio_args(f, 0.0, 1, 0.25)).contains("atempo=0.5,atempo=0.5[a]"), "0,25 : deux fois 0,5");
    }
}
