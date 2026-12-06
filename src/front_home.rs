//! Barre du haut (état, jeu, Clip, REC), dock de navigation en bas, sous-onglets en pilules, et l'onglet
//! « Accueil » : le dernier clip en grand, les raccourcis, les clips suivants.
use crate::cmd::{Cmd, VideoAct};
use crate::front::{Front, Tab, bytes, dur, when};
use crate::front_b::dur_words;
use crate::gfx::{Col, F, R, hex, md, pal, r, scene, text_w};
use crate::widgets::{Btn, Ui, id, idn};

/// Hauteur de la barre du haut, et place gardée en bas pour le dock.
pub const TOP_H: f32 = 56.0;
pub const DOCK_H: f32 = 64.0;

/// « les 3 dernières minutes », « la dernière minute », « les 45 dernières secondes ».
fn last_words(s: u32) -> String {
    match s {
        60 => "la dernière minute".to_string(),
        s if s % 60 == 0 => format!("les {} dernières minutes", s / 60),
        s if s < 60 => format!("les {s} dernières secondes"),
        s => format!("les dernières {}", dur_words(s)),
    }
}

/// Entrées du dock : onglet, libellé, icône, sous-onglets (pilules en haut de l'onglet).
const NAV: [(Tab, &str, &str, &[(Tab, &str)]); 6] = [
    (Tab::Home, "Accueil", "home", &[]),
    (Tab::Videos, "Vidéos", "video", &[]),
    (Tab::Clip, "Réglages", "sliders", &[(Tab::Clip, "Capture"), (Tab::Audio, "Son"), (Tab::Advanced, "Raccourcis et système")]),
    (Tab::Stats, "FPS", "perf", &[]),
    (Tab::Tools, "Outils", "tools", &[(Tab::Tools, "Nettoyage"), (Tab::Drivers, "Pilotes")]),
    (Tab::Experimental, "Expérimental", "flask", &[]),
];

fn group(t: Tab) -> Option<usize> {
    NAV.iter().position(|(tab, _, _, subs)| *tab == t || subs.iter().any(|(s, _)| *s == t))
}

/// Touches d'un raccourci (« Ctrl+Suppr ») dessinées en capuchons, alignées à droite sur `right`.
/// Renvoie le x de gauche.
fn keycaps(ui: &mut Ui, right: f32, cy: f32, k: &str) -> f32 {
    let f = F::m(11.5, 600);
    let parts: Vec<&str> = k.split('+').collect();
    let widths: Vec<f32> = parts.iter().map(|p| text_w(p, f) + 10.0).collect();
    let mut kx = right - widths.iter().sum::<f32>() - 3.0 * (parts.len() as f32 - 1.0);
    let left = kx;
    for (part, pw) in parts.iter().zip(widths) {
        let cap = r(kx, cy - 10.0, pw, 20.0);
        ui.c.rrect(r(cap.x, cap.y + 1.0, cap.w, cap.h), 5.0, pal::LINE2);
        ui.c.rrect(cap, 5.0, pal::RAISE);
        ui.c.text_in(cap, 0, part, f, pal::TEXT);
        kx += pw + 3.0;
    }
    left
}

/// Pilule d'information de la barre du haut.
fn pill(ui: &mut Ui, x: f32, y: f32, h: f32, w: f32) -> R {
    let q = r(x, y, w, h);
    ui.c.rrect(q, h / 2.0, pal::PANEL);
    ui.c.border(q, h / 2.0, 1.0, pal::LINE);
    q
}

/// Fond sombre dégradé en bas d'une image : le texte posé dessus reste net quelle que soit l'image.
fn scrim(ui: &mut Ui, q: R, from: f32, rad: f32) {
    let s = r(q.x, q.y + q.h * from, q.w, q.h * (1.0 - from));
    ui.c.grad(s, rad, true, &[(0.0, Col(10, 9, 18, 0)), (0.55, Col(10, 9, 18, 150)), (1.0, Col(10, 9, 18, 225))]);
}

impl Front {
    /// Barre du haut : logo, état de la capture, dernier jeu ; à droite Clip, REC et les boutons de fenêtre.
    pub fn top_bar(&mut self, ui: &mut Ui, w: f32) {
        let (y, h) = (13.0, 30.0);
        crate::gfx::logo(ui.c, 18.0, 18.0, 20.0, 1.0, tiny_skia::Transform::identity());
        let mut x = 46.0 + ui.c.text(46.0, 0.0, TOP_H, "Clipper", F::s(15.5, 700).ls(-0.02), pal::TEXT) + 16.0;
        // État : prêt / REC / pause, et ce qui est gardé.
        let (led, state, rest) = if self.recording {
            let s = self.rec_t0.elapsed().as_secs();
            self.wake_in(std::time::Duration::from_secs(1));
            (pal::REC, "REC".to_string(), format!("{:02}:{:02}", s / 60, s % 60))
        } else if self.cfg.clipping {
            (pal::OK, "Prêt".to_string(), format!("{} s gardées · {}p{}", self.cfg.buffer_secs, self.cfg.clip.height, self.cfg.clip.fps))
        } else {
            (pal::OFF, "En pause".to_string(), "rien n'est enregistré".to_string())
        };
        let (fb, fr) = (F::s(12.5, 650), F::s(12.5, 400));
        let pw = 30.0 + text_w(&state, fb) + 7.0 + text_w(&rest, fr) + 14.0;
        let q = pill(ui, x, y, h, pw);
        ui.c.circle(q.x + 15.0, q.cy(), 7.0, led.a(0.18));
        ui.led(q.x + 15.0, q.cy(), 8.0, led);
        let tx = q.x + 27.0 + ui.c.text(q.x + 27.0, q.y, h, &state, fb, pal::TEXT) + 7.0;
        ui.c.text(tx, q.y, h, &rest, fr, pal::TEXT3);
        x = q.right() + 8.0;
        // Dernier jeu clippé, avec l'icône de son exe.
        let ip = (18.0 * ui.c.s).round() as u32;
        if self.game.as_ref().is_none_or(|(p, _)| *p != ip) {
            self.game = Some((ip, crate::gameicon::load(ip, pal::PANEL)));
        }
        if let Some((_, Some((name, icon)))) = &self.game {
            let nw = text_w(name, fb).min(180.0);
            let q = pill(ui, x, y, h, 12.0 + 18.0 + 8.0 + nw + 14.0);
            let iq = r(q.x + 12.0, q.y + 6.0, 18.0, 18.0);
            match icon {
                Some(img) => {
                    ui.c.blit(img.data(), img.width(), img.height(), iq.x, iq.y);
                    ui.c.corners(iq, 4.0, pal::PANEL);
                }
                None => ui.c.icon("b-clip", iq.x + 1.0, iq.y + 1.0, 16.0, pal::TEXT3),
            }
            ui.c.text_cut(iq.right() + 8.0, q.y, h, nw, name, fb, pal::TEXT);
        }

        // À droite, de droite à gauche : fermer, agrandir, réduire, puis REC et Clip.
        let mut rx = w - 1.0 - 8.0 - 36.0;
        let wy = (TOP_H - 32.0) / 2.0;
        let q = r(rx, wy, 36.0, 32.0);
        if ui.wbtn(id("wClose"), q, "x", true) && self.closing.is_none() {
            self.flush();
            self.player.pause();
            self.closing = Some(ui.now);
        }
        self.tooltip(ui, id("wClose"), q, "Fermer");
        rx -= 4.0 + 36.0;
        let q = r(rx, wy, 36.0, 32.0);
        if ui.wbtn(id("wMax"), q, if self.maximized { "restore" } else { "max" }, false) {
            self.toggle_max();
        }
        self.tooltip(ui, id("wMax"), q, if self.maximized { "Restaurer (F11)" } else { "Agrandir (F11)" });
        rx -= 4.0 + 36.0;
        let q = r(rx, wy, 36.0, 32.0);
        if ui.wbtn(id("wMin"), q, "min", false) {
            self.send(Cmd::Minimize);
        }
        self.tooltip(ui, id("wMin"), q, "Réduire");
        rx -= 16.0;
        if self.cfg.clipping {
            let rec = if self.recording { "Arrêter le REC" } else { "REC" };
            let bw = Ui::btn_w(rec, true, Btn::N);
            rx -= bw;
            let q = r(rx, wy, bw, 32.0);
            if ui.btn(id("top-rec"), q, rec, Some("rec"), if self.recording { Btn::D } else { Btn::N }) {
                self.send(Cmd::Rec);
            }
            let tip = format!("Enregistre toute une partie ({})", self.hk[1].clone().unwrap_or_default());
            self.tooltip(ui, id("top-rec"), q, &tip);
            rx -= 8.0;
        }
        let (label, icon) = if self.cfg.clipping { ("Clip", "b-clip") } else { ("Activer", "check") };
        let bw = Ui::btn_w(label, true, Btn::P) + 6.0;
        rx -= bw;
        let q = r(rx, wy, bw, 32.0);
        if ui.btn(id("top-clip"), q, label, Some(icon), Btn::P) {
            if self.cfg.clipping {
                self.send(Cmd::Clip);
            } else {
                self.set("clipping", serde_json::json!(true));
            }
        }
        let tip = if self.cfg.clipping { format!("Garde {} ({})", last_words(self.cfg.buffer_secs), self.hk[0].clone().unwrap_or_default()) } else { "Reprendre l'enregistrement en continu".into() };
        self.tooltip(ui, id("top-clip"), q, &tip);
    }

    /// Dock de navigation, centré en bas de la fenêtre.
    pub fn dock(&mut self, ui: &mut Ui, w: f32, h: f32) {
        let (cw, ch, pad, sep) = (80.0, 44.0, 5.0, 11.0);
        // Filets : avant Réglages, et avant Expérimental (à part, à l'essai).
        let dw = NAV.len() as f32 * cw + 2.0 * sep + 2.0 * pad;
        let q = r(((w - dw) / 2.0).round(), h - 8.0 - ch - 2.0 * pad, dw, ch + 2.0 * pad);
        ui.c.shadow(q, 16.0, 6.0, 16.0, pal::BLACK.a(0.45));
        ui.c.rrect(q, 16.0, pal::PANEL);
        ui.c.border(q, 16.0, 1.0, pal::LINE);
        let cur = group(self.tab);
        let mut cx = q.x + pad;
        let mut pick = None;
        for (i, (tab, label, icon, _)) in NAV.iter().enumerate() {
            if i == 2 || i == 5 {
                ui.c.rect(r(cx + 5.0, q.y + 14.0, 1.0, q.h - 28.0), pal::LINE);
                cx += sep;
            }
            let cell = r(cx, q.y + pad, cw, ch);
            let on = cur == Some(i);
            let hot = ui.hot(cell);
            if ui.click(idn("dock", i), cell) {
                pick = Some(*tab);
            }
            if on || hot {
                ui.c.rrect(cell, 12.0, if on { pal::RAISE } else { pal::RAISE.a(0.5) });
            }
            let fg = if on { pal::TEXT } else if hot { pal::TEXT2 } else { pal::TEXT3 };
            ui.c.icon(icon, cell.cx() - 9.0, cell.y + 5.0, 18.0, if on { pal::SIGNAL } else { fg });
            ui.c.text_in(r(cell.x, cell.y + 24.0, cell.w, 18.0), 0, label, F::s(11.5, if on { 600 } else { 500 }), fg);
            if *tab == Tab::Tools && self.drv.status == "update" {
                ui.led(cell.cx() + 13.0, cell.y + 7.0, 7.0, pal::WARN);
            }
            cx += cw;
        }
        if let Some(t) = pick {
            self.select_tab(t);
        }
    }

    /// Sous-onglets en pilules (Réglages, Outils) en haut du corps. Renvoie le corps restant.
    pub fn group_pills(&mut self, ui: &mut Ui, body: R) -> R {
        let Some(subs) = group(self.tab).map(|g| NAV[g].3).filter(|s| !s.is_empty()) else { return body };
        let (mut x, y, h) = (body.x + 20.0, body.y + 6.0, 32.0);
        let f = F::s(13.0, 600);
        let mut pick = None;
        for (i, (t, label)) in subs.iter().enumerate() {
            let pw = text_w(label, f) + 30.0;
            let q = r(x, y, pw, h);
            let on = *t == self.tab;
            let hot = ui.hot(q);
            if ui.click(idn("pill", i) ^ id(label), q) {
                pick = Some(*t);
            }
            ui.c.rrect(q, h / 2.0, if on { pal::TEXT } else if hot { pal::RAISE } else { pal::PANEL });
            if !on {
                ui.c.border(q, h / 2.0, 1.0, pal::LINE);
            }
            ui.c.text_in(q, 0, label, f, if on { pal::BODY } else { pal::TEXT2 });
            if *t == Tab::Drivers && self.drv.status == "update" {
                ui.led(q.right() - 9.0, q.y + 8.0, 7.0, pal::WARN);
            }
            x += pw + 8.0;
        }
        if let Some(t) = pick {
            self.select_tab(t);
        }
        r(body.x, y + h, body.w, body.bottom() - y - h)
    }

    /// Miniature d'un clip dans `q` (image ou scène de repli), coins arrondis sur `bg`.
    fn tile(&mut self, ui: &mut Ui, q: R, stem: &str, rad: f32, bg: Col) {
        let (pw, ph) = ((q.w * ui.c.s).round() as u32, (q.h * ui.c.s).round() as u32);
        match self.thumb(stem, pw, ph) {
            Some(img) => {
                ui.c.blit(img.data(), img.width(), img.height(), q.x, q.y);
                ui.c.corners(q, rad, bg);
            }
            None => scene(ui.c, q, rad),
        }
    }

    pub fn tab_home(&mut self, ui: &mut Ui, body: R) {
        if self.vids.is_none() && !self.home_asked {
            self.home_asked = true;
            self.send(Cmd::Videos);
        }
        let (x, w) = (body.x + 20.0, body.w - 40.0);
        let mut y = body.y + 6.0;
        let bottom = body.bottom() - 4.0;

        // Pas en administrateur : une ligne, qui ne cache rien. La croix la masque jusqu'au prochain lancement.
        if !self.elevated && !self.admin_note_closed {
            let on = self.cfg.admin_mode;
            let label = if on { "Relancer en administrateur" } else { "Activer" };
            let q = r(x, y, w, 38.0);
            ui.c.rrect(q, 10.0, pal::WARN.a(0.07));
            ui.c.border(q, 10.0, 1.0, pal::WARN.a(0.28));
            ui.c.icon("lock", q.x + 12.0, q.y + 11.0, 16.0, pal::WARN);
            let text = if on {
                "**Pas en administrateur :** Clipper n'a pas pu s'élever, le compteur FPS en jeu reste vide."
            } else {
                "**Mode limité :** sans droits administrateur, le compteur FPS en jeu reste vide."
            };
            let bw = Ui::btn_w(label, false, Btn::N);
            let sp = md(text, F::s(12.5, 400), pal::TEXT3, 600, pal::TEXT);
            ui.c.para(q.x + 38.0, q.y + 10.0, q.w - 38.0 - bw - 54.0, 18.0, &sp, true);
            let busy = self.admin_busy;
            let go = ui.btn(id("adm-go"), r(q.right() - 40.0 - bw, q.y + 5.0, bw, 28.0), label, None, Btn::N.off(busy));
            let close = ui.wbtn(id("adm-x"), r(q.right() - 34.0, q.y + 5.0, 28.0, 28.0), "x", false);
            if close {
                self.admin_note_closed = true;
            } else if go && on {
                self.send(Cmd::RelaunchAdmin);
            } else if go {
                self.admin_busy = true;
                self.send(Cmd::AdminMode(true));
            }
            y += 38.0 + 12.0;
        }

        let list: Vec<(std::path::PathBuf, String, String, bool, f64, u64, u64)> =
            self.vids.as_ref().map_or(vec![], |l| l.iter().take(5).map(|v| (v.path.clone(), v.stem.clone(), v.name.clone(), v.rec, v.secs, v.date, v.bytes)).collect());
        let key = self.hk[0].clone().unwrap_or_else(|| "Alt+X".into());
        let gap = 14.0;

        // Rangée du bas (clips suivants) : affichée si le dernier clip garde assez de hauteur au-dessus.
        let n_small = 4usize;
        let sw = ((w - gap * (n_small as f32 - 1.0)) / n_small as f32).floor();
        let sh = (sw * 9.0 / 16.0).round();
        let row_h = 28.0 + sh;
        let show_row = list.len() > 1 && bottom - y - row_h - gap >= 230.0;
        let top_h = if show_row { bottom - y - row_h - gap } else { bottom - y };

        // ---------- dernier clip en grand ----------
        let side_w = 340.0;
        let hero = r(x, y, w - side_w - gap, top_h);
        let mut pick = None;
        // Clip lu jusqu'au bout : retour à l'aperçu de base (avant : la dernière image restait figée).
        let t = &self.player.t;
        if self.home_play && !t.playing && t.dur > 0.0 && self.player.pos() >= t.dur - 0.1 {
            self.home_play = false;
        }
        // Un clip choisi ici se lit à la place du grand aperçu, sans quitter l'accueil.
        let playing =if self.home_play { self.v_sel.clone().filter(|p| list.iter().any(|v| &v.0 == p)) } else { None };
        match list.first() {
            _ if playing.is_some() => {
                self.player_view(ui, hero, 16.0);
                let xq = r(hero.right() - 12.0 - 32.0, hero.y + 12.0, 32.0, 32.0);
                ui.c.rrect(xq, 16.0, Col(10, 9, 18, 200));
                if ui.wbtn(id("home-stop"), xq, "x", false) {
                    self.player.pause();
                    self.home_play = false;
                }
                self.tooltip(ui, id("home-stop"), xq, "Revenir à l'aperçu");
            }
            // Suppression demandée ici : la même confirmation que dans Mes vidéos, sur l'image du clip.
            Some((path, stem, ..)) if self.del_box && self.v_sel.as_ref() == Some(path) => {
                self.tile(ui, hero, stem, 16.0, pal::BODY);
                scrim(ui, hero, 0.3, 16.0);
                let w = (hero.w - 40.0).min(440.0);
                self.del_confirm(ui, hero.x + 20.0, hero.bottom() - 20.0 - 150.0, w, 1);
            }
            Some((path, stem, name, rec, secs, date, size)) => {
                let hot = ui.hot(hero);
                self.tile(ui, hero, stem, 16.0, pal::BODY);
                scrim(ui, hero, 0.38, 16.0);
                ui.c.border(hero, 16.0, 1.0, if hot { pal::LINE2 } else { pal::LINE });
                // En haut : CLIP / REC et l'icône du jeu.
                let bw = self.badge(ui, hero.x + 14.0, hero.y + 14.0, *rec);
                self.game_tag(ui, hero.x + 18.0 + bw, hero.y + 14.0, path);
                // Titre et actions, sur le fond sombre du bas.
                let by = hero.bottom() - 18.0 - 34.0;
                ui.c.text_cut(hero.x + 20.0, by - 66.0, 30.0, hero.w - 40.0, crate::library::clip_title(name.rsplit_once('.').map_or(name.as_str(), |(a, _)| a)), F::s(22.0, 750).ls(-0.02), pal::WHITE);
                // Quand, combien de temps, quelle taille : sous le titre (avant : un cadran en haut à droite de l'image).
                let meta = format!("Dernier clip · {} · {} · {}", when(*date), dur(*secs), bytes(*size));
                ui.c.text_cut(hero.x + 20.0, by - 36.0, 18.0, hero.w - 40.0, &meta, F::s(12.5, 400), pal::TEXT2);
                let mut bx = hero.x + 20.0;
                let mut act = None;
                let acts = [("Lire", Some("play"), Btn::P), ("Pour Discord", Some("dl"), Btn::N), ("Vertical", Some("screen"), Btn::N), ("Supprimer", Some("trash"), Btn::N)];
                for (i, (label, icon, st)) in acts.into_iter().enumerate() {
                    let bw = Ui::btn_w(label, icon.is_some(), st) + 4.0;
                    if ui.btn(idn("hero", i), r(bx, by, bw, 34.0), label, icon, st) {
                        act = Some(i);
                    }
                    bx += bw + 8.0;
                }
                let p = path.clone();
                match act {
                    Some(0) => pick = Some(p),
                    Some(1) => self.send(Cmd::Video(VideoAct::Discord(10_000_000), p)),
                    Some(2) => self.send(Cmd::Video(VideoAct::Vertical(true), p)),
                    Some(_) => {
                        // Ce clip seul (pas une sélection de Mes vidéos), puis confirmation selon les réglages.
                        (self.v_sel, self.home_play) = (Some(p), false);
                        self.v_multi.clear();
                        self.ask_delete();
                    }
                    None => {
                        if ui.click(id("hero-img"), r(hero.x, hero.y, hero.w, by - 74.0 - hero.y)) {
                            pick = Some(p);
                        }
                    }
                }
            }
            None => {
                ui.c.rrect(hero, 16.0, pal::PANEL);
                ui.c.border(hero, 16.0, 1.0, pal::LINE);
                let t = if self.vids.is_none() {
                    "Chargement des vidéos…".to_string()
                } else if self.cfg.clipping {
                    format!("Aucun clip pour l'instant. En jeu, appuie sur **{key}** : {} deviennent une vidéo, ici.", last_words(self.cfg.buffer_secs))
                } else {
                    "Clipper est en pause : rien n'est enregistré. Le bouton **Activer**, en haut, relance l'enregistrement en continu.".to_string()
                };
                let sp = md(&t, F::s(14.0, 400), pal::TEXT3, 600, pal::TEXT);
                let th = ui.c.para(0.0, 0.0, hero.w - 80.0, 22.0, &sp, false);
                ui.c.para(hero.x + 40.0, hero.y + (hero.h - th) / 2.0, hero.w - 80.0, 22.0, &sp, true);
            }
        }

        // ---------- raccourcis, à droite ----------
        let side = r(hero.right() + gap, y, side_w, top_h);
        ui.c.rrect(side, 16.0, pal::PANEL);
        ui.c.border(side, 16.0, 1.0, pal::LINE);
        ui.c.text(side.x + 18.0, side.y + 12.0, 26.0, "Tes raccourcis", F::s(15.0, 700).ls(-0.01), pal::TEXT);
        let rows: [(&str, String, Option<String>); 5] = [
            ("Clip instantané", format!("Garde {}", last_words(self.cfg.buffer_secs)), self.hk[0].clone()),
            ("REC", "Toute une partie, sans limite".into(), self.hk[1].clone()),
            ("Marque-page", "Trait jaune dans le clip".into(), self.hk[5].clone()),
            ("Barre en jeu", "Clips et réglages sans quitter".into(), self.hk[2].clone()),
            ("Compteur FPS", "FPS, CPU et GPU par-dessus le jeu".into(), self.hk[3].clone()),
        ];
        let drv_new = (self.drv.status == "update").then(|| self.drv.latest.clone());
        let foot = if drv_new.is_some() { 44.0 } else { 0.0 };
        let rh = ((side.h - 50.0 - 8.0 - foot) / rows.len() as f32).clamp(36.0, 54.0);
        let mut ry = side.y + 46.0;
        for (i, (name, hint, k)) in rows.iter().enumerate() {
            if i > 0 {
                ui.c.rect(r(side.x + 18.0, ry, side.w - 36.0, 1.0), pal::LINE);
            }
            let left = k.as_deref().map_or(side.right() - 18.0, |k| keycaps(ui, side.right() - 18.0, ry + rh / 2.0, k));
            let tw = left - 10.0 - side.x - 18.0;
            let two = rh >= 46.0;
            let ny = if two { ry + rh / 2.0 - 18.0 } else { ry };
            ui.c.text_cut(side.x + 18.0, ny, if two { 19.0 } else { rh }, tw, name, F::s(13.0, 600), pal::TEXT);
            if two {
                ui.c.text_cut(side.x + 18.0, ny + 19.0, 17.0, tw, hint, F::s(11.5, 400), pal::OFF);
            }
            ry += rh;
        }
        if let Some(v) = drv_new {
            let q = r(side.x + 10.0, side.bottom() - 10.0 - 34.0, side.w - 20.0, 34.0);
            let hot = ui.hot(q);
            ui.c.rrect(q, 10.0, if hot { pal::WARN.a(0.16) } else { pal::WARN.a(0.09) });
            ui.led(q.x + 14.0, q.cy(), 7.0, pal::WARN);
            ui.c.text(q.x + 26.0, q.y, q.h, &format!("Pilote {v} disponible"), F::s(12.5, 600), pal::TEXT);
            ui.c.icon("chev", q.right() - 24.0, q.y + 10.0, 14.0, pal::TEXT3);
            if ui.click(id("home-drv"), q) {
                self.select_tab(Tab::Drivers);
            }
        }

        // ---------- clips suivants ----------
        if show_row {
            let ry = bottom - row_h;
            let mut hx = x + ui.c.text(x, ry, 20.0, "Derniers clips", F::s(14.0, 700), pal::TEXT);
            if let Some(free) = self.free.get(&self.cfg.out_dir) {
                hx += 10.0;
                ui.c.text(hx, ry, 20.0, &format!("{} · {} libres", self.cfg.out_dir.display(), bytes(*free)), F::s(12.0, 400), pal::OFF);
            }
            // À droite : tout voir, ouvrir le dossier.
            let mut ax = x + w;
            for (i, label) in ["Tout voir", "Ouvrir le dossier"].into_iter().enumerate() {
                let aw = text_w(label, F::s(12.5, 600));
                ax -= aw;
                let aq = r(ax, ry, aw, 20.0);
                let hot = ui.hot(aq);
                if ui.click(idn("home-a", i), aq) {
                    if i == 0 {
                        self.select_tab(Tab::Videos);
                    } else {
                        let p = self.cfg.out_dir.clone();
                        self.send(Cmd::Video(VideoAct::OpenFolder, p));
                    }
                }
                ui.c.text(aq.x, aq.y, aq.h, label, F::s(12.5, 600), if hot { hex(0xc4b8ff) } else if i == 0 { pal::SIGNAL } else { pal::TEXT3 });
                ax -= 18.0;
            }
            let ty = ry + 28.0;
            for (i, (path, stem, _, rec, secs, date, _)) in list.iter().skip(1).take(n_small).enumerate() {
                let q = r(x + i as f32 * (sw + gap), ty, sw, sh);
                let hot = ui.hot(q);
                self.tile(ui, q, stem, 12.0, pal::BODY);
                scrim(ui, q, 0.5, 12.0);
                ui.c.border(q, 12.0, 1.0, if hot { pal::TEXT3 } else { pal::LINE });
                let bw = self.badge(ui, q.x + 8.0, q.y + 8.0, *rec);
                self.game_tag(ui, q.x + 12.0 + bw, q.y + 8.0, path);
                let d = dur(*secs);
                let dw = text_w(&d, F::m(11.0, 600)) + 14.0;
                let dq = r(q.right() - 8.0 - dw, q.y + 8.0, dw, 20.0);
                ui.c.rrect(dq, 10.0, Col(10, 9, 18, 200));
                ui.c.text_in(dq, 0, &d, F::m(11.0, 600), pal::TEXT);
                ui.c.text_cut(q.x + 10.0, q.bottom() - 28.0, 20.0, q.w - 20.0, &when(*date), F::s(12.5, 650), pal::WHITE);
                if ui.click(idn("home-v", i), q) {
                    pick = Some(path.clone());
                }
            }
        }
        if let Some(p) = pick {
            // Lu dans le grand cadre de l'accueil (le même clip reste choisi dans Mes vidéos).
            self.home_play = true;
            self.pick(Some(p));
            if let Some((p, secs, audio, true)) = self.cur().map(|v| (v.path.clone(), v.secs, v.audio, v.video)) {
                self.player.open_playing(&p, secs, audio);
            }
        }
    }
}

impl Front {
    /// Expérimental : fonctions à l'essai, désactivées par défaut, clairement signalées. À gauche les options,
    /// à droite un aperçu du dernier clip avec ses moments forts et les exports « kills ».
    pub fn tab_experimental(&mut self, ui: &mut Ui, body: R) {
        let x = body.x + 20.0;
        let lw = ((body.w - 64.0) * 0.5).floor();
        let mut y = body.y + 20.0;
        let tag = "EXPÉRIMENTAL";
        let f = F::s(11.0, 700);
        let tq = r(x, y, text_w(tag, f) + 20.0, 22.0);
        ui.c.rrect(tq, 11.0, pal::WARN.a(0.14));
        ui.c.border(tq, 11.0, 1.0, pal::WARN.a(0.5));
        ui.c.text_in(tq, 0, tag, f, pal::WARN);
        y += 32.0;
        ui.c.text(x, y, 28.0, "Fonctions à l'essai", F::s(18.0, 700).ls(-0.01), pal::TEXT);
        y += 30.0;
        y += ui.hint(x, y, lw, "Elles peuvent se tromper ou changer. Toujours sur la vidéo enregistrée, jamais dans le jeu : aucun risque avec les anti-triches.");
        y += 8.0;
        let rows = [
            ("experimental_kills", "Repérer les moments forts", "Valorant : le bandeau de kill sur l'image (précis). Autres jeux : les pics du son, tirs, buts, cris (approximatif). Un trait rouge par moment dans le lecteur.", self.cfg.experimental_kills),
            ("exp_discord_kills", "Pour Discord : seulement les kills", "Le bouton « Pour Discord » ne garde que les kills, 4 s avant et 2 s après chacun, avec coupures, sous 10 Mo.", self.cfg.exp_discord_kills),
            ("exp_vertical_kills", "Vertical : seulement les kills", "Le bouton « Vertical » fait de même en 1080x1920 pour TikTok et Shorts.", self.cfg.exp_vertical_kills),
            ("share_detection", "Aider à améliorer la détection", "Pour repérer les moments importants dans tous les jeux. Garde seulement, sur Valorant, un petit carré gris de 80×80 autour du bandeau de kill, et sur les autres jeux le volume (un nombre par quart de seconde) : jamais la vidéo, le son ni ton pseudo.", self.cfg.share_detection == Some(true)),
        ];
        for (i, (key, title, hint, v)) in rows.into_iter().enumerate() {
            if i > 0 {
                y = self.sw_sep(ui.c, x, y, lw);
            }
            let (hit, h) = self.sw_row(ui, id(key), x, y, lw, title, hint, v, false);
            if hit {
                self.set(key, serde_json::json!(!v));
                self.marks = None; // traits rouges affichés ou retirés tout de suite
            }
            y += h;
        }

        // ---------- aperçu du dernier clip, à droite ----------
        if self.vids.is_none() && !self.home_asked {
            self.home_asked = true;
            self.send(Cmd::Videos);
        }
        let rx = x + lw + 24.0;
        let rw = body.right() - 20.0 - rx;
        let card = r(rx, body.y + 20.0, rw, body.bottom() - 16.0 - body.y - 20.0);
        ui.c.rrect(card, 16.0, pal::PANEL);
        ui.c.border(card, 16.0, 1.0, pal::LINE);
        let (cx, cw) = (card.x + 16.0, card.w - 32.0);
        let mut cy = card.y + 14.0;
        ui.c.text(cx, cy, 22.0, "Aperçu sur ton dernier clip", F::s(14.0, 700), pal::TEXT);
        cy += 30.0;
        let last = self.vids.as_ref().and_then(|l| l.first()).map(|v| (v.path.clone(), v.stem.clone(), v.name.clone(), v.secs));
        let Some((path, stem, name, secs)) = last else {
            ui.hint(cx, cy, cw, "Aucun clip pour l'instant : l'aperçu apparaîtra ici après le premier.");
            return;
        };
        let th = (cw * 9.0 / 16.0).min(card.bottom() - cy - 150.0).max(60.0);
        let tq = r(cx, cy, cw, th);
        self.tile(ui, tq, &stem, 10.0, pal::PANEL);
        ui.c.border(tq, 10.0, 1.0, pal::LINE);
        cy += th + 10.0;
        ui.c.text_cut(cx, cy, 18.0, cw, name.rsplit_once('.').map_or(name.as_str(), |(a, _)| a), F::s(12.5, 600), pal::TEXT);
        cy += 24.0;
        // Barre du clip avec ses moments forts (cherchés une fois en fond s'ils ne le sont pas encore).
        if self.exp_kills.as_ref().is_none_or(|(p, _)| *p != path) {
            self.exp_kills = Some((path.clone(), crate::library::read_times(&path, crate::library::KILLS)));
        }
        let kills = self.exp_kills.as_ref().and_then(|(_, k)| k.clone());
        if kills.is_none() && self.kills_asked.insert(path.clone()) {
            self.send(Cmd::Video(VideoAct::Kills, path.clone()));
        }
        let bar = r(cx, cy, cw, 6.0);
        ui.c.rrect(bar, 3.0, pal::RAISE);
        let n = kills.as_ref().map_or(0, Vec::len);
        for k in kills.iter().flatten() {
            let mx = bar.x + bar.w * (k / secs.max(1.0)).clamp(0.0, 1.0) as f32;
            ui.c.rrect(r(mx - 1.5, bar.y - 4.0, 3.0, 14.0), 1.5, pal::REC);
        }
        cy += 16.0;
        let info = match kills {
            None => "Recherche des moments forts…".to_string(),
            Some(_) if n == 0 => "Aucun moment fort repéré dans ce clip.".to_string(),
            Some(_) => format!("{n} moment{} fort{} repéré{}", if n > 1 { "s" } else { "" }, if n > 1 { "s" } else { "" }, if n > 1 { "s" } else { "" }),
        };
        ui.c.text(cx, cy, 18.0, &info, F::s(12.0, 400), pal::TEXT3);
        cy += 28.0;
        let acts: [(&str, &'static str, VideoAct); 3] =
            [("Discord kills (exp.)", "dl", VideoAct::DiscordKills), ("Vertical kills (exp.)", "screen", VideoAct::VerticalKills), ("Moments forts (exp.)", "b-clip", VideoAct::Highlights)];
        let mut bx = cx;
        for (i, (label, icon, act)) in acts.into_iter().enumerate() {
            let bw = Ui::btn_w(label, true, Btn::N);
            if bx + bw > cx + cw {
                (bx, cy) = (cx, cy + 40.0);
            }
            if ui.btn(idn("exp-act", i), r(bx, cy, bw, 32.0), label, Some(icon), if i == 0 { Btn::P } else { Btn::N }) {
                self.send(Cmd::Video(act, path.clone()));
            }
            bx += bw + 8.0;
        }
    }
}

impl Front {
    /// Page plein écran (comme la page de mise à jour), reposée à chaque version sans « oui » : partager ou non les extraits de
    /// détection. Rien n'est gardé ni envoyé avant la réponse ; modifiable ensuite dans Expérimental.
    pub fn share_page(&mut self, ui: &mut Ui, w: f32, h: f32) {
        ui.c.rect(r(0.0, 0.0, w, h), pal::GROUND);
        ui.c.glow(w / 2.0, h / 2.0, 380.0, pal::SIGNAL.a(0.08));
        ui.c.border(r(0.0, 0.0, w, h), 0.0, 1.0, hex(0x35304c));
        crate::gfx::logo(ui.c, 22.0, 17.0, 22.0, 1.0, tiny_skia::Transform::identity());
        ui.c.text(52.0, 13.0, 30.0, "Clipper", F::s(15.0, 700).ls(-0.01), pal::TEXT);
        let q = r(((w - 660.0) / 2.0).round(), ((h - 530.0) / 2.0).round().max(36.0), 660.0, 530.0);
        ui.c.shadow(q, 16.0, 18.0, 30.0, pal::BLACK.a(0.5));
        ui.c.rrect(q, 16.0, pal::PANEL);
        ui.c.border(q, 16.0, 1.0, pal::LINE2);
        let (x, cw) = (q.x + 36.0, q.w - 72.0);
        ui.c.icon("flask", q.x + (q.w - 34.0) / 2.0, q.y + 28.0, 34.0, pal::SIGNAL);
        let centered = |ui: &mut Ui, y: f32, lh: f32, t: &str, f: F, col: Col| {
            ui.c.text(q.x + ((q.w - text_w(t, f)) / 2.0).round(), y, lh, t, f, col);
        };
        centered(ui, q.y + 76.0, 30.0, "Aide Clipper à trouver tes meilleurs moments", F::s(21.0, 700).ls(-0.01), pal::TEXT);
        centered(ui, q.y + 108.0, 20.0, "Dans tous tes jeux : kills, buts, éliminations, clutchs.", F::s(13.0, 400), pal::TEXT3);
        let rows: [(&'static str, Col, &str); 4] = [
            ("flask", pal::SIGNAL, "**Pourquoi on te demande :** sur **Valorant**, Clipper lit déjà le bandeau de kill à l’image, c’est précis. Sur les autres jeux, il devine encore au son, et il rate des actions. Pour reconnaître les buts sur **Rocket League**, les éliminations sur **Fortnite** ou les rounds sur **CS2**, il lui faut beaucoup de vrais exemples."),
            ("play", pal::SIGNAL, "**Ce que tu y gagnes :** des **Moments forts** qui gardent les bonnes actions et coupent les temps morts, des clips **Discord** et **TikTok** prêts à poster. Plus on est nombreux à aider, plus la détection s’améliore vite, pour tout le monde."),
            ("check", pal::OK, "**Ce qui est gardé, sur ton PC :** sur Valorant, un petit carré gris de 80×80 pixels autour du bandeau de kill. Sur les autres jeux, seulement le **volume** (un nombre par quart de seconde). L’analyse attend la fin de ta partie : ton jeu ne ralentit pas."),
            ("x", pal::REC, "**Jamais :** la vidéo, le son, ta voix, ton pseudo, le nom de tes clips. Tu changes d’avis quand tu veux dans **Expérimental**."),
        ];
        let mut y = q.y + 144.0;
        for (icon, col, text) in rows {
            ui.c.rrect(r(x, y, 26.0, 26.0), 8.0, col.a(0.14));
            ui.c.icon(icon, x + 5.0, y + 5.0, 16.0, col);
            let sp = md(text, F::s(13.0, 400), pal::TEXT2, 650, pal::TEXT);
            let th = ui.c.para(x + 40.0, y + 3.0, cw - 40.0, 19.0, &sp, true);
            y += th.max(26.0) + 14.0;
        }
        let bw = ((cw - 12.0) / 2.0).floor();
        let by = q.bottom() - 36.0 - 46.0;
        let yes = ui.btn(id("share-yes"), r(x, by, bw, 46.0), "Oui, j'aide", Some("check"), Btn::P);
        let no = ui.btn(id("share-no"), r(x + bw + 12.0, by, bw, 46.0), "Non merci", None, Btn::N);
        if yes || no {
            self.set("share_detection", serde_json::json!(yes));
            self.set("share_asked", serde_json::json!(env!("CARGO_PKG_VERSION")));
        }
        // Glisser la fenêtre : appui hors de l'encadré.
        if ui.i.pressed && ui.s.active == 0 && !q.has(ui.i.mouse) && self.intro.is_none() {
            self.send(Cmd::Drag);
        }
    }
}
