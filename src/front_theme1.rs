//! Barre latérale (logo, navigation avec sous-onglets indentés, état de la capture, Clip et REC), fine
//! barre de titre à droite (page, dernier jeu, boutons de fenêtre), et l'onglet « Accueil » : le dernier
//! clip en grand, les raccourcis, les clips suivants.
use crate::cmd::{Cmd, VideoAct};
use crate::front::{Front, Tab, bytes, dur, when};
use crate::front_b::dur_words;
use crate::gfx::{Col, F, R, hex, md, pal, r, scene, text_w};
use crate::widgets::{Btn, Ui, id, idn};

/// Largeur de la barre latérale, hauteur de la barre de titre (zone de glisser).
pub const SIDE_W: f32 = 208.0;
pub const TOP_H: f32 = 48.0;
/// Navigation : y de la première entrée, hauteur d'une entrée, d'un sous-onglet, filet entre groupes.
pub const NAV_Y: f32 = 68.0;
pub const NAV_H: f32 = 40.0;
pub const SUB_H: f32 = 32.0;
pub const NAV_SEP: f32 = 17.0;

/// « les 3 dernières minutes », « la dernière minute », « les 45 dernières secondes ».
fn last_words(s: u32) -> String {
    match s {
        60 => "la dernière minute".to_string(),
        s if s % 60 == 0 => format!("les {} dernières minutes", s / 60),
        s if s < 60 => format!("les {s} dernières secondes"),
        s => format!("les dernières {}", dur_words(s)),
    }
}

/// Entrées de la barre latérale : onglet, libellé, icône, sous-onglets (indentés sous l'entrée active).
const NAV: [(Tab, &str, &str, &[(Tab, &str)]); 6] = [
    (Tab::Home, "Accueil", "home", &[]),
    (Tab::Videos, "Vidéos", "video", &[]),
    (Tab::Clip, "Réglages", "sliders", &[(Tab::Clip, "Capture"), (Tab::Audio, "Son"), (Tab::Advanced, "Raccourcis et système")]),
    (Tab::Stats, "FPS", "perf", &[]),
    (Tab::Tools, "Outils", "tools", &[(Tab::Tools, "Nettoyage"), (Tab::Drivers, "Pilotes")]),
    (Tab::Look, "Apparence", "palette", &[]),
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

/// Pilule d'information de la barre de titre.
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
    /// Barre de titre de la zone de droite : page en cours, dernier jeu, réduire / agrandir / fermer.
    pub fn v1_top_bar(&mut self, ui: &mut Ui, w: f32) {
        let x0 = SIDE_W + 24.0;
        // Page en cours : « Réglages › Son ».
        let g = group(self.tab);
        let mut x = x0;
        if let Some(g) = g {
            let (_, label, _, subs) = NAV[g];
            x += ui.c.text(x, 0.0, TOP_H, label, F::s(15.0, 700).ls(-0.01), pal::TEXT);
            if let Some((_, sub)) = subs.iter().find(|(t, _)| *t == self.tab) {
                ui.c.icon("chev", x + 6.0, (TOP_H - 14.0) / 2.0, 14.0, pal::OFF);
                x += 24.0 + ui.c.text(x + 24.0, 0.0, TOP_H, sub, F::s(15.0, 500), pal::TEXT3);
            }
        }

        // À droite, de droite à gauche : fermer, agrandir, réduire.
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
        rx -= 14.0;

        // Dernier jeu clippé, avec l'icône de son exe, calé à gauche des boutons de fenêtre.
        let ip = (18.0 * ui.c.s).round() as u32;
        if self.game.as_ref().is_none_or(|(p, _)| *p != ip) {
            self.game = Some((ip, crate::gameicon::load(ip, pal::PANEL)));
        }
        if let Some((_, Some((name, icon)))) = &self.game {
            let fb = F::s(12.5, 600);
            let nw = text_w(name, fb).min(180.0);
            let pw = 12.0 + 18.0 + 8.0 + nw + 14.0;
            if rx - pw > x + 16.0 {
                let q = pill(ui, rx - pw, (TOP_H - 30.0) / 2.0, 30.0, pw);
                let iq = r(q.x + 12.0, q.y + 6.0, 18.0, 18.0);
                match icon {
                    Some(img) => {
                        ui.c.blit(img.data(), img.width(), img.height(), iq.x, iq.y);
                        ui.c.corners(iq, 4.0, pal::PANEL);
                    }
                    None => ui.c.icon("b-clip", iq.x + 1.0, iq.y + 1.0, 16.0, pal::TEXT3),
                }
                ui.c.text_cut(iq.right() + 8.0, q.y, 30.0, nw, name, fb, pal::TEXT);
            }
        }
    }

    /// Barre latérale : logo, navigation (sous-onglets de l'entrée active indentés dessous), puis en bas
    /// l'état de la capture et les boutons Clip et REC en pleine largeur.
    pub fn v1_sidebar(&mut self, ui: &mut Ui, h: f32) {
        let side = r(0.0, 0.0, SIDE_W, h);
        ui.c.rect(side, pal::GROUND);
        ui.c.rect(r(SIDE_W - 1.0, 0.0, 1.0, h), pal::LINE);
        crate::gfx::logo(ui.c, 20.0, 15.0, 20.0, 1.0, tiny_skia::Transform::identity());
        ui.c.text(48.0, 0.0, TOP_H + 2.0, "Clipper", F::s(16.0, 700).ls(-0.02), pal::TEXT);

        // ---------- navigation ----------
        let (x, iw) = (12.0, SIDE_W - 24.0);
        let (cur, drv) = (group(self.tab), self.drv.status == "update");
        let mut y = NAV_Y;
        let mut pick = None;
        for (i, (tab, label, icon, subs)) in NAV.iter().enumerate() {
            if i == 2 {
                ui.c.rect(r(x + 10.0, y + (NAV_SEP - 1.0) / 2.0, iw - 20.0, 1.0), pal::LINE);
                y += NAV_SEP;
            }
            let cell = r(x, y, iw, NAV_H);
            let on = cur == Some(i);
            let hot = ui.hot(cell);
            if ui.click(idn("side", i), cell) {
                pick = Some(*tab);
            }
            if on || hot {
                ui.c.rrect(cell, 10.0, if on { pal::RAISE } else { pal::RAISE.a(0.5) });
            }
            if on {
                ui.c.rrect(r(cell.x, cell.y + 11.0, 3.0, cell.h - 22.0), 1.5, pal::SIGNAL);
            }
            let fg = if on { pal::TEXT } else if hot { pal::TEXT2 } else { pal::TEXT3 };
            ui.c.icon(icon, cell.x + 14.0, cell.cy() - 9.0, 18.0, if on { pal::SIGNAL } else { fg });
            ui.c.text(cell.x + 44.0, cell.y, cell.h, label, F::s(13.5, if on { 650 } else { 500 }), fg);
            if *tab == Tab::Tools && drv {
                ui.led(cell.right() - 16.0, cell.cy(), 7.0, pal::WARN);
            }
            y += NAV_H + 2.0;
            // Sous-onglets, indentés sous l'entrée active, reliés par un filet vertical.
            if on && !subs.is_empty() {
                let top = y;
                for (j, (t, sl)) in subs.iter().enumerate() {
                    let sq = r(x + 30.0, y, iw - 30.0, SUB_H);
                    let son = *t == self.tab;
                    let shot = ui.hot(sq);
                    if ui.click(idn("side-sub", j) ^ id(sl), sq) {
                        pick = Some(*t);
                    }
                    if son || shot {
                        ui.c.rrect(sq, 8.0, if son { pal::SIGNAL_SOFT } else { pal::RAISE.a(0.5) });
                    }
                    let f = F::s(12.5, if son { 650 } else { 500 });
                    // Libellé long (« Raccourcis et système ») : un cran plus petit plutôt que coupé.
                    let f = if text_w(sl, f) > sq.w - 22.0 { F::s(12.0, if son { 650 } else { 500 }) } else { f };
                    ui.c.text(sq.x + 12.0, sq.y, sq.h, sl, f, if son { pal::TEXT } else if shot { pal::TEXT2 } else { pal::TEXT3 });
                    if *t == Tab::Drivers && drv {
                        ui.led(sq.right() - 12.0, sq.cy(), 7.0, pal::WARN);
                    }
                    y += SUB_H + 2.0;
                }
                ui.c.rect(r(x + 22.0, top + 4.0, 1.0, y - top - 10.0), pal::LINE2);
                y += 4.0;
            }
        }
        if let Some(t) = pick {
            self.select_tab(t);
        }

        // ---------- en bas : état, Clip, REC ----------
        let bh = 36.0;
        let mut by = h - 14.0 - bh;
        if self.cfg.clipping {
            let rec = if self.recording { "Arrêter le REC" } else { "REC" };
            let q = r(x, by, iw, bh);
            if ui.btn(id("side-rec"), q, rec, Some("rec"), if self.recording { Btn::D } else { Btn::N }) {
                self.send(Cmd::Rec);
            }
            let tip = format!("Enregistre toute une partie ({})", self.hk[1].clone().unwrap_or_default());
            self.tooltip(ui, id("side-rec"), q, &tip);
            by -= 8.0 + bh;
        }
        let (label, icon) = if self.cfg.clipping { ("Clip", "b-clip") } else { ("Activer", "check") };
        let q = r(x, by, iw, bh);
        if ui.btn(id("side-clip"), q, label, Some(icon), Btn::P) {
            if self.cfg.clipping {
                self.send(Cmd::Clip);
            } else {
                self.set("clipping", serde_json::json!(true));
            }
        }
        let tip = if self.cfg.clipping { format!("Garde {} ({})", last_words(self.cfg.buffer_secs), self.hk[0].clone().unwrap_or_default()) } else { "Reprendre l'enregistrement en continu".into() };
        self.tooltip(ui, id("side-clip"), q, &tip);

        // État : prêt / REC / pause, et ce qui est gardé, sur deux lignes au-dessus des boutons.
        let (led, state, rest) = if self.recording {
            let s = self.rec_t0.elapsed().as_secs();
            self.wake_in(std::time::Duration::from_secs(1));
            (pal::REC, "REC".to_string(), format!("En cours · {:02}:{:02}", s / 60, s % 60))
        } else if self.cfg.clipping {
            (pal::OK, "Prêt".to_string(), format!("{} s gardées · {}p{}", self.cfg.buffer_secs, self.cfg.clip.height, self.cfg.clip.fps))
        } else {
            (pal::OFF, "En pause".to_string(), "Rien n'est enregistré".to_string())
        };
        let sq = r(x, by - 12.0 - 58.0, iw, 58.0);
        if sq.y > y + 8.0 {
            ui.c.rrect(sq, 12.0, pal::PANEL);
            ui.c.border(sq, 12.0, 1.0, pal::LINE);
            ui.c.circle(sq.x + 18.0, sq.y + 19.0, 7.0, led.a(0.18));
            ui.led(sq.x + 18.0, sq.y + 19.0, 8.0, led);
            ui.c.text(sq.x + 32.0, sq.y + 8.0, 22.0, &state, F::s(13.5, 650), pal::TEXT);
            ui.c.text_cut(sq.x + 12.0, sq.y + 31.0, 18.0, sq.w - 24.0, &rest, F::s(12.0, 400), pal::TEXT3);
        }
    }


    /// Miniature d'un clip dans `q` (image ou scène de repli), coins arrondis sur `bg`.
    fn v1_tile(&mut self, ui: &mut Ui, q: R, stem: &str, rad: f32, bg: Col) {
        let (pw, ph) = ((q.w * ui.c.s).round() as u32, (q.h * ui.c.s).round() as u32);
        match self.thumb(stem, pw, ph) {
            Some(img) => {
                ui.c.blit(img.data(), img.width(), img.height(), q.x, q.y);
                ui.c.corners(q, rad, bg);
            }
            None => scene(ui.c, q, rad),
        }
    }

    pub fn v1_tab_home(&mut self, ui: &mut Ui, body: R) {
        // Accueil sans défilement : tout tient dans la zone de droite, sans rien de flottant dessous.
        if self.vids.is_none() && !self.home_asked {
            self.home_asked = true;
            self.send(Cmd::Videos);
        }
        let (x, w) = (body.x + 24.0, body.w - 48.0);
        let mut y = body.y + 4.0;
        let bottom = body.bottom() - 20.0;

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
        // Colonne des raccourcis : plus étroite quand la barre latérale prend la place.
        let side_w = (w * 0.36).clamp(296.0, 360.0);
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
                self.v1_tile(ui, hero, stem, 16.0, pal::BODY);
                scrim(ui, hero, 0.3, 16.0);
                let w = (hero.w - 40.0).min(440.0);
                self.del_confirm(ui, hero.x + 20.0, hero.bottom() - 20.0 - 150.0, w, 1);
            }
            Some((path, stem, name, rec, secs, date, size)) => {
                let hot = ui.hot(hero);
                self.v1_tile(ui, hero, stem, 16.0, pal::BODY);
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
                    "Clipper est en pause : rien n'est enregistré. Le bouton **Activer**, en bas à gauche, relance l'enregistrement en continu.".to_string()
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
                self.v1_tile(ui, q, stem, 12.0, pal::BODY);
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
    /// Apparence « Barre latérale » : navigation à gauche, fine barre de titre, corps à droite jusqu'en bas.
    pub fn v1_layout(&mut self, ui: &mut Ui, w: f32, h: f32) {
        ui.s.foot = 0.0;
        self.v1_sidebar(ui, h);
        self.v1_top_bar(ui, w);
        self.drag_zone(ui, TOP_H, &[]);
        let body = r(SIDE_W, TOP_H, w - SIDE_W - 1.0, h - TOP_H - 1.0);
        if self.tab == Tab::Home {
            self.v1_tab_home(ui, body);
        } else {
            self.tab_body(ui, body);
        }
    }
}