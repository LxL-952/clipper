//! Variante « aperçu plein écran » : pilules flottantes en verre sombre en haut (état, navigation, Clip /
//! REC / fenêtre), sous-onglets en pilules en haut du panneau flottant, et l'onglet « Accueil » : le dernier
//! clip en fond bord à bord, son titre et ses actions en bas à gauche, les clips suivants en îlot.
use crate::cmd::{Cmd, VideoAct};
use crate::front::{Front, Tab, bytes, dur, when};
use crate::front_b::dur_words;
use crate::gfx::{Col, F, R, hex, md, pal, r, scene, text_w};
use crate::widgets::{Btn, Ui, id, idn};

/// Hauteur de la zone des pilules du haut (zone de glisser de la fenêtre), et marge des cadres flottants.
pub const TOP_H: f32 = 62.0;
pub const EDGE: f32 = 10.0;
/// Pilules du haut : position et hauteur.
const PY: f32 = 11.0;
const PH: f32 = 40.0;
const NAV_F: F = F::s(13.0, 600);

/// « les 3 dernières minutes », « la dernière minute », « les 45 dernières secondes ».
fn last_words(s: u32) -> String {
    match s {
        60 => "la dernière minute".to_string(),
        s if s % 60 == 0 => format!("les {} dernières minutes", s / 60),
        s if s < 60 => format!("les {s} dernières secondes"),
        s => format!("les dernières {}", dur_words(s)),
    }
}

/// Entrées de la navigation : onglet, libellé, icône, sous-onglets (pilules en haut du panneau).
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

/// Cadre en verre sombre (pilules, cartes posées sur l'image).
fn glass(ui: &mut Ui, q: R, rad: f32) {
    ui.c.shadow(q, rad, 6.0, 16.0, pal::BLACK.a(0.4));
    ui.c.rrect(q, rad, pal::PANEL.a(0.88));
    ui.c.border(q, rad, 1.0, pal::LINE);
}

/// Fond sombre dégradé en bas d'une image : le texte posé dessus reste net quelle que soit l'image.
fn scrim(ui: &mut Ui, q: R, from: f32, rad: f32) {
    let s = r(q.x, q.y + q.h * from, q.w, q.h * (1.0 - from));
    ui.c.grad(s, rad, true, &[(0.0, Col(10, 9, 18, 0)), (0.55, Col(10, 9, 18, 150)), (1.0, Col(10, 9, 18, 225))]);
}

impl Front {
    /// État de la capture : pastille, mot, détail.
    fn status(&self) -> (Col, String, String) {
        if self.recording {
            let s = self.rec_t0.elapsed().as_secs();
            (pal::REC, "REC".to_string(), format!("{:02}:{:02}", s / 60, s % 60))
        } else if self.cfg.clipping {
            (pal::OK, "Prêt".to_string(), format!("{} s gardées · {}p{}", self.cfg.buffer_secs, self.cfg.clip.height, self.cfg.clip.fps))
        } else {
            (pal::OFF, "En pause".to_string(), "rien n'est enregistré".to_string())
        }
    }

    /// Libellés et largeurs de Clip et REC (REC absent en pause).
    fn top_btns(&self) -> ((&'static str, &'static str, f32), Option<(&'static str, f32)>) {
        let (label, icon) = if self.cfg.clipping { ("Clip", "b-clip") } else { ("Activer", "check") };
        let clip = (label, icon, Ui::btn_w(label, true, Btn::P) + 6.0);
        let rec = self.cfg.clipping.then(|| {
            let t = if self.recording { "Arrêter le REC" } else { "REC" };
            (t, Ui::btn_w(t, true, Btn::N))
        });
        (clip, rec)
    }

    /// Pilule de droite : Clip, REC, puis réduire / agrandir / fermer.
    fn right_pill(&self, w: f32) -> R {
        let ((_, _, cw), rec) = self.top_btns();
        let inner = cw + rec.map_or(0.0, |(_, rw)| 6.0 + rw) + 13.0 + 3.0 * 34.0 + 2.0 * 2.0;
        let pw = 6.0 + inner + 6.0;
        r(w - EDGE - pw, PY, pw, PH)
    }

    /// Largeur minimale de la pilule d'état (logo, pastille, mot).
    fn left_min(&self) -> f32 {
        let (_, state, _) = self.status();
        14.0 + 20.0 + 12.0 + 16.0 + text_w(&state, F::s(12.5, 650)) + 16.0
    }

    /// Pilule de navigation et ses cases : au centre de la fenêtre si la place le permet, sinon entre la
    /// pilule d'état et celle de droite.
    pub(crate) fn nav_cells(&self, w: f32) -> (R, Vec<R>) {
        let ws: Vec<f32> = NAV.iter().map(|(_, label, _, _)| 12.0 + 16.0 + 7.0 + text_w(label, NAV_F) + 14.0).collect();
        let nw = 4.0 + ws.iter().sum::<f32>() + 4.0;
        let (lo, hi) = (EDGE + self.left_min() + 12.0, self.right_pill(w).x - 12.0);
        let mut x = ((w - nw) / 2.0).round();
        if x + nw > hi {
            x = (hi - nw).round();
        }
        x = x.max(lo);
        let q = r(x, PY, nw, PH);
        let mut cx = q.x + 4.0;
        let cells = ws
            .iter()
            .map(|cw| {
                let c = r(cx, q.y + 4.0, *cw, PH - 8.0);
                cx += cw;
                c
            })
            .collect();
        (q, cells)
    }

    /// Pilules flottantes du haut, dessinées en calque. Renvoie leurs cadres (hors zone de glisser).
    pub fn top_bar(&mut self, ui: &mut Ui, w: f32) -> Vec<R> {
        if self.recording {
            self.wake_in(std::time::Duration::from_secs(1));
        }
        let (nav, cells) = self.nav_cells(w);
        let right = self.right_pill(w);
        let (led, state, rest) = self.status();
        let (fb, fr) = (F::s(12.5, 650), F::s(12.5, 400));
        // Pilule d'état : le détail seulement s'il tient en entier, puis le dernier jeu clippé s'il reste la place.
        let min = self.left_min();
        let full = min + 8.0 + text_w(&rest, fr);
        let room = nav.x - 12.0 - EDGE;
        let show_rest = full <= room;
        let ip = (18.0 * ui.c.s).round() as u32;
        if self.game.as_ref().is_none_or(|(p, _)| *p != ip) {
            self.game = Some((ip, crate::gameicon::load(ip, pal::PANEL)));
        }
        let game = match &self.game {
            Some((_, Some((name, icon)))) if show_rest => {
                let gw = 17.0 + 18.0 + 8.0 + text_w(name, fb).min(160.0);
                (full + gw <= room).then(|| (name.clone(), icon.clone(), gw))
            }
            _ => None,
        };
        let lw = if show_rest { full + game.as_ref().map_or(0.0, |g| g.2) } else { min.min(room) };
        let left = r(EDGE, PY, lw, PH);
        for q in [left, nav, right] {
            ui.cover(q);
        }
        let free = ui.s.popup.is_none();
        let (cur, drv) = (group(self.tab), self.drv.status == "update");
        ui.overlay(|ui| {
            // ---------- état ----------
            glass(ui, left, PH / 2.0);
            crate::gfx::logo(ui.c, left.x + 14.0, left.y + 10.0, 20.0, 1.0, tiny_skia::Transform::identity());
            let lx = left.x + 14.0 + 20.0 + 12.0;
            ui.c.circle(lx + 7.0, left.cy(), 7.0, led.a(0.18));
            ui.led(lx + 7.0, left.cy(), 8.0, led);
            let tx = lx + 16.0 + ui.c.text(lx + 16.0, left.y, PH, &state, fb, pal::TEXT) + 8.0;
            if show_rest {
                let gx = tx + ui.c.text(tx, left.y, PH, &rest, fr, pal::TEXT3) + 8.0;
                if let Some((name, icon, gw)) = &game {
                    ui.c.rect(r(gx, left.y + 12.0, 1.0, PH - 24.0), pal::LINE);
                    let iq = r(gx + 9.0, left.cy() - 9.0, 18.0, 18.0);
                    match icon {
                        Some(img) => {
                            ui.c.blit(img.data(), img.width(), img.height(), iq.x, iq.y);
                            ui.c.corners(iq, 4.0, pal::PANEL);
                        }
                        None => ui.c.icon("b-clip", iq.x + 1.0, iq.y + 1.0, 16.0, pal::TEXT3),
                    }
                    ui.c.text_cut(iq.right() + 8.0, left.y, PH, gw - 35.0, name, fb, pal::TEXT);
                }
            }

            // ---------- navigation ----------
            glass(ui, nav, PH / 2.0);
            let mut pick = None;
            for (i, ((tab, label, icon, _), cell)) in NAV.iter().zip(&cells).enumerate() {
                let on = cur == Some(i);
                let hot = free && ui.hot(*cell);
                if free && ui.click(idn("nav", i), *cell) {
                    pick = Some(*tab);
                }
                if on || hot {
                    ui.c.rrect(*cell, cell.h / 2.0, if on { pal::RAISE } else { pal::RAISE.a(0.5) });
                }
                let fg = if on { pal::TEXT } else if hot { pal::TEXT2 } else { pal::TEXT3 };
                ui.c.icon(icon, cell.x + 12.0, cell.cy() - 8.0, 16.0, if on { pal::SIGNAL } else { fg });
                ui.c.text(cell.x + 12.0 + 16.0 + 7.0, cell.y, cell.h, label, NAV_F.wt(if on { 650 } else { 550 }), fg);
                if *tab == Tab::Tools && drv {
                    ui.led(cell.x + 26.0, cell.y + 7.0, 7.0, pal::WARN);
                }
            }
            if let Some(t) = pick {
                self.select_tab(t);
            }

            // ---------- Clip, REC, fenêtre ----------
            glass(ui, right, PH / 2.0);
            let ((label, icon, cw), rec) = self.top_btns();
            // 6 px tout autour : les boutons ne touchent plus le bord de la pilule.
            let (y, bh) = (right.y + 5.0, PH - 10.0);
            let mut x = right.x + 6.0;
            let q = r(x, y, cw, bh);
            if ui.btn(id("top-clip"), q, label, Some(icon), Btn::P) && free {
                if self.cfg.clipping {
                    self.send(Cmd::Clip);
                } else {
                    self.set("clipping", serde_json::json!(true));
                }
            }
            let tip = if self.cfg.clipping { format!("Garde {} ({})", last_words(self.cfg.buffer_secs), self.hk[0].clone().unwrap_or_default()) } else { "Reprendre l'enregistrement en continu".into() };
            self.tooltip(ui, id("top-clip"), q, &tip);
            x += cw;
            if let Some((t, rw)) = rec {
                x += 6.0;
                let q = r(x, y, rw, bh);
                if ui.btn(id("top-rec"), q, t, Some("rec"), if self.recording { Btn::D } else { Btn::N }) && free {
                    self.send(Cmd::Rec);
                }
                let tip = format!("Enregistre toute une partie ({})", self.hk[1].clone().unwrap_or_default());
                self.tooltip(ui, id("top-rec"), q, &tip);
                x += rw;
            }
            ui.c.rect(r(x + 6.0, right.y + 11.0, 1.0, PH - 22.0), pal::LINE);
            x += 13.0;
            let q = r(x, y, 34.0, bh);
            if ui.wbtn(id("wMin"), q, "min", false) && free {
                self.send(Cmd::Minimize);
            }
            self.tooltip(ui, id("wMin"), q, "Réduire");
            x += 36.0;
            let q = r(x, y, 34.0, bh);
            if ui.wbtn(id("wMax"), q, if self.maximized { "restore" } else { "max" }, false) && free {
                self.toggle_max();
            }
            self.tooltip(ui, id("wMax"), q, if self.maximized { "Restaurer (F11)" } else { "Agrandir (F11)" });
            x += 36.0;
            let q = r(x, y, 34.0, bh);
            if ui.wbtn(id("wClose"), q, "x", true) && free && self.closing.is_none() {
                self.flush();
                self.player.pause();
                self.closing = Some(ui.now);
            }
            self.tooltip(ui, id("wClose"), q, "Fermer");
        });
        vec![left, nav, right]
    }

    /// Sous-onglets en pilules (Réglages, Outils) en haut du panneau. Renvoie le corps restant.
    pub fn group_pills(&mut self, ui: &mut Ui, body: R) -> R {
        let Some(subs) = group(self.tab).map(|g| NAV[g].3).filter(|s| !s.is_empty()) else { return body };
        let (mut x, y, h) = (body.x + 14.0, body.y + 12.0, 32.0);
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
        // 10 px sous les pilules : le haut des colonnes ne les touche pas.
        r(body.x, y + h + 10.0, body.w, body.bottom() - y - h - 10.0)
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

    /// Apparence « Plein écran » : l'accueil remplit la fenêtre ; les autres onglets dans un grand panneau
    /// flottant aux coins arrondis, sous les pilules du haut, dessinées ensuite (en calque).
    pub fn v4_layout(&mut self, ui: &mut Ui, w: f32, h: f32) {
        ui.s.foot = 8.0;
        if self.tab == Tab::Home {
            self.tab_home(ui, r(0.0, 0.0, w, h));
        } else {
            ui.c.rect(r(0.0, 0.0, w, h), pal::GROUND);
            let panel = r(EDGE, TOP_H, w - 2.0 * EDGE, h - TOP_H - EDGE);
            ui.c.shadow(panel, 16.0, 6.0, 18.0, pal::BLACK.a(0.35));
            ui.c.rrect(panel, 16.0, pal::BODY);
            let body = self.group_pills(ui, panel);
            self.tab_body(ui, body);
            ui.c.corners(panel, 16.0, pal::GROUND);
            ui.c.border(panel, 16.0, 1.0, pal::LINE);
        }
        let pills = self.top_bar(ui, w);
        self.drag_zone(ui, TOP_H, &pills);
    }

    /// Accueil immersif : `full` est toute la fenêtre ; les pilules du haut sont dessinées par-dessus ensuite.
    pub fn tab_home(&mut self, ui: &mut Ui, full: R) {
        if self.vids.is_none() && !self.home_asked {
            self.home_asked = true;
            self.send(Cmd::Videos);
        }
        let (w, h) = (full.w, full.h);
        let list: Vec<(std::path::PathBuf, String, String, bool, f64, u64, u64)> =
            self.vids.as_ref().map_or(vec![], |l| l.iter().take(5).map(|v| (v.path.clone(), v.stem.clone(), v.name.clone(), v.rec, v.secs, v.date, v.bytes)).collect());
        let key = self.hk[0].clone().unwrap_or_else(|| "Alt+X".into());

        // Clip lu jusqu'au bout : retour à l'aperçu de base.
        let t = &self.player.t;
        if self.home_play && !t.playing && t.dur > 0.0 && self.player.pos() >= t.dur - 0.1 {
            self.home_play = false;
        }
        let playing = if self.home_play { self.v_sel.clone().filter(|p| list.iter().any(|v| &v.0 == p)) } else { None };

        // ---------- fond : le dernier clip bord à bord, sous un voile ----------
        ui.c.rect(full, pal::GROUND);
        if let Some((path, stem, ..)) = list.first() {
            let (path, stem) = (path.clone(), stem.clone());
            // Image décodée à la taille de la fenêtre ; une seule à la fois (pas une par pas de redimensionnement).
            let px = (((w * ui.c.s).round() as u32).max(16) & !1, ((h * ui.c.s).round() as u32).max(16) & !1);
            let done = self.poster.as_ref().is_none_or(|p| p.2.lock().unwrap().is_some());
            if self.poster.as_ref().is_none_or(|p| p.0 != path || (p.1 != px && done)) {
                self.poster = Some((path.clone(), px, self.player.poster(&path, px)));
            }
            let drawn = self.poster.as_ref().is_some_and(|(_, size, img)| match img.lock().unwrap().as_ref() {
                Some(data) => {
                    // Taille changée, nouvelle image en route : l'ancienne, mise à l'échelle, en attendant.
                    if *size == px { ui.c.blit(data, size.0, size.1, full.x, full.y) } else { ui.c.blit_scaled(data, size.0, size.1, full) }
                    true
                }
                None => false,
            });
            if !drawn {
                self.tile(ui, full, &stem, 0.0, pal::GROUND);
            }
            ui.c.grad(r(0.0, 0.0, w, 140.0), 0.0, true, &[(0.0, Col(10, 9, 18, 200)), (1.0, Col(10, 9, 18, 0))]);
            scrim(ui, full, 0.35, 0.0);
            if playing.is_some() {
                ui.c.rect(full, Col(10, 9, 18, 170));
            }
        }

        // ---------- pilote à jour, en haut à droite sous les pilules ----------
        let mut y = TOP_H;
        let mut right = w - EDGE;
        let mut drv_q = None;
        if let Some(v) = (self.drv.status == "update" && playing.is_none()).then(|| self.drv.latest.clone()) {
            let t = format!("Pilote {v} disponible");
            let q = r(right - (26.0 + text_w(&t, F::s(12.5, 600)) + 34.0), y, 26.0 + text_w(&t, F::s(12.5, 600)) + 34.0, 34.0);
            let hot = ui.hot(q);
            glass(ui, q, 17.0);
            if hot {
                ui.c.rrect(q, 17.0, pal::WARN.a(0.12));
            }
            ui.led(q.x + 15.0, q.cy(), 7.0, pal::WARN);
            ui.c.text(q.x + 26.0, q.y, q.h, &t, F::s(12.5, 600), pal::TEXT);
            ui.c.icon("chev", q.right() - 26.0, q.y + 10.0, 14.0, pal::TEXT3);
            // Clic traité avec les boutons de la bande admin, après la zone de clic de l'image.
            drv_q = Some(q);
            right = q.x - 10.0;
        }

        // Pas en administrateur : une bande en verre sous les pilules. La croix la masque jusqu'au prochain lancement.
        let mut admin = None;
        if !self.elevated && !self.admin_note_closed {
            let on = self.cfg.admin_mode;
            let label = if on { "Relancer en administrateur" } else { "Activer" };
            let text = if on {
                "**Pas en administrateur :** Clipper n'a pas pu s'élever, le compteur FPS en jeu reste vide."
            } else {
                "**Mode limité :** sans droits administrateur, le compteur FPS en jeu reste vide."
            };
            let bw = Ui::btn_w(label, false, Btn::N);
            let sp = md(text, F::s(12.5, 400), pal::TEXT3, 600, pal::TEXT);
            let tw_need = text_w(text.replace("**", "").as_str(), F::s(12.5, 450)) + 8.0;
            let qw = (38.0 + tw_need + 16.0 + bw + 40.0).min(right - EDGE);
            let tw = qw - 38.0 - bw - 54.0;
            let th = ui.c.para(0.0, 0.0, tw, 18.0, &sp, false);
            let qh = (th + 20.0).max(40.0);
            let q = r(EDGE, y, qw, qh);
            glass(ui, q, 12.0);
            ui.c.rrect(q, 12.0, pal::WARN.a(0.06));
            ui.c.icon("lock", q.x + 13.0, q.cy() - 8.0, 16.0, pal::WARN);
            ui.c.para(q.x + 38.0, q.y + (qh - th) / 2.0, tw, 18.0, &sp, true);
            admin = Some((q, label, on, bw));
            y += qh + 10.0;
        }

        // ---------- lecture dans l'accueil : le lecteur sous les pilules ----------
        if playing.is_some() {
            self.home_admin(ui, admin, drv_q);
            let q = r(EDGE, y, w - 2.0 * EDGE, h - y - EDGE);
            self.player_view(ui, q, 16.0);
            let xq = r(q.right() - 12.0 - 32.0, q.y + 12.0, 32.0, 32.0);
            ui.c.rrect(xq, 16.0, Col(10, 9, 18, 200));
            if ui.wbtn(id("home-stop"), xq, "x", false) {
                self.player.pause();
                self.home_play = false;
            }
            self.tooltip(ui, id("home-stop"), xq, "Revenir à l'aperçu");
            return;
        }

        let Some((path, _, name, rec, secs, date, size)) = list.first().cloned() else {
            // Rien à montrer : un message en verre, au centre.
            let t = if self.vids.is_none() {
                "Chargement des vidéos…".to_string()
            } else if self.cfg.clipping {
                format!("Aucun clip pour l'instant. En jeu, appuie sur **{key}** : {} deviennent une vidéo, ici.", last_words(self.cfg.buffer_secs))
            } else {
                "Clipper est en pause : rien n'est enregistré. Le bouton **Activer**, en haut, relance l'enregistrement en continu.".to_string()
            };
            let sp = md(&t, F::s(14.0, 400), pal::TEXT3, 600, pal::TEXT);
            let cw = (w - 2.0 * EDGE - 40.0).min(520.0);
            let th = ui.c.para(0.0, 0.0, cw - 56.0, 22.0, &sp, false);
            let q = r(((w - cw) / 2.0).round(), (y + (h - y - th - 56.0) / 2.0).round(), cw, th + 56.0);
            glass(ui, q, 16.0);
            ui.c.para(q.x + 28.0, q.y + 28.0, cw - 56.0, 22.0, &sp, true);
            self.home_admin(ui, admin, drv_q);
            return;
        };

        // ---------- mise en page du bas : carte du clip, îlot des suivants ----------
        let acts = [("Lire", Some("play"), Btn::P), ("Pour Discord", Some("dl"), Btn::N), ("Vertical", Some("screen"), Btn::N), ("Supprimer", Some("trash"), Btn::N)];
        let aws: Vec<f32> = acts.iter().map(|(l, i, s)| Ui::btn_w(l, i.is_some(), *s) + 4.0).collect();
        let acts_w = aws.iter().sum::<f32>() + 8.0 * 3.0;
        let title = crate::library::clip_title(name.rsplit_once('.').map_or(name.as_str(), |(a, _)| a)).to_string();
        let tf = F::s(22.0, 750).ls(-0.02);
        let meta = format!("Dernier clip · {} · {} · {}", when(date), dur(secs), bytes(size));
        let mf = F::s(12.5, 400);
        let card_w = (acts_w.max(text_w(&title, tf).min(560.0)).max(text_w(&meta, mf)) + 40.0).min(w - 2.0 * EDGE).ceil();
        let card_h = 16.0 + 17.0 + 10.0 + 30.0 + 2.0 + 18.0 + 14.0 + 34.0 + 18.0;

        let next: Vec<_> = list.iter().skip(1).take(4).cloned().collect();
        let n = next.len();
        let (gap, ipad) = (8.0, 12.0);
        let island_for = |tw: f32| {
            let th = (tw * 9.0 / 16.0).round();
            (4.0 * tw + 3.0 * gap + 2.0 * ipad, ipad + 20.0 + 8.0 + th + ipad, th)
        };
        let side = w - 2.0 * EDGE - card_w - 12.0;
        let tw_side = ((side - 2.0 * ipad - 3.0 * gap) / 4.0).floor().min(176.0);
        let stacked = tw_side < 112.0;
        let tw = if stacked { ((w - 2.0 * EDGE - 2.0 * ipad - 3.0 * gap) / 4.0).floor().min(176.0) } else { tw_side };
        let (iw, ih, th) = island_for(tw);
        let island = (n > 0).then(|| if stacked { r(EDGE, h - EDGE - ih, iw, ih) } else { r(w - EDGE - iw, h - EDGE - ih, iw, ih) });
        let card_bottom = match island {
            Some(i) if stacked => i.y - 10.0,
            _ => h - EDGE,
        };
        let card = r(EDGE, card_bottom - card_h, card_w, card_h);
        let top_of_bottom = island.map_or(card.y, |i| i.y.min(card.y));

        // Clic sur l'image (hors pilules et cartes) : lire. Déclaré d'abord, les cartes au-dessus l'emportent.
        let mut pick = None;
        if !self.del_box && ui.click(id("hero-img"), r(0.0, y, w, top_of_bottom - 10.0 - y)) {
            pick = Some(path.clone());
        }
        self.home_admin(ui, admin, drv_q);

        // ---------- carte du dernier clip, ou la confirmation de suppression à sa place ----------
        if self.del_box && self.v_sel.as_ref() == Some(&path) {
            let dw = (w - 2.0 * EDGE).min(440.0);
            // Hauteur du cadre de confirmation (aide sur une ligne à cette largeur) : posé au ras de la marge.
            self.del_confirm(ui, EDGE, h - EDGE - 133.0, dw, 1);
        } else {
            glass(ui, card, 16.0);
            let bw = self.badge(ui, card.x + 20.0, card.y + 16.0, rec);
            self.game_tag(ui, card.x + 24.0 + bw, card.y + 16.0, &path);
            let ty = card.y + 16.0 + 17.0 + 10.0;
            ui.c.text_cut(card.x + 20.0, ty, 30.0, card.w - 40.0, &title, tf, pal::WHITE);
            ui.c.text_cut(card.x + 20.0, ty + 32.0, 18.0, card.w - 40.0, &meta, mf, pal::TEXT2);
            let by = card.bottom() - 18.0 - 34.0;
            let mut bx = card.x + 20.0;
            let mut act = None;
            for (i, ((label, icon, st), aw)) in acts.into_iter().zip(&aws).enumerate() {
                if ui.btn(idn("hero", i), r(bx, by, *aw, 34.0), label, icon, st) {
                    act = Some(i);
                }
                bx += aw + 8.0;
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
                None => {}
            }
        }

        // ---------- îlot des clips suivants ----------
        if let Some(isl) = island {
            glass(ui, isl, 16.0);
            let hy = isl.y + ipad;
            let hx = isl.x + ipad;
            ui.c.text(hx, hy, 20.0, "Clips suivants", F::s(13.5, 700), pal::TEXT);
            let mut ax = isl.right() - ipad;
            for (i, label) in ["Tout voir", "Ouvrir le dossier"].into_iter().enumerate() {
                let aw = text_w(label, F::s(12.5, 600));
                ax -= aw;
                let aq = r(ax, hy, aw, 20.0);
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
                ax -= 16.0;
            }
            let ty = hy + 20.0 + 8.0;
            for (i, (path, stem, _, rec, secs, date, _)) in next.iter().enumerate() {
                let q = r(isl.x + ipad + i as f32 * (tw + gap), ty, tw, th);
                let hot = ui.hot(q);
                self.tile(ui, q, stem, 10.0, pal::PANEL);
                scrim(ui, q, 0.45, 10.0);
                ui.c.border(q, 10.0, 1.0, if hot { pal::TEXT3 } else { pal::LINE });
                let bw = self.badge(ui, q.x + 7.0, q.y + 7.0, *rec);
                if tw >= 140.0 {
                    self.game_tag(ui, q.x + 11.0 + bw, q.y + 7.0, path);
                }
                let d = dur(*secs);
                let dw = text_w(&d, F::m(11.0, 600)) + 12.0;
                let dq = r(q.right() - 7.0 - dw, q.y + 7.0, dw, 18.0);
                ui.c.rrect(dq, 9.0, Col(10, 9, 18, 200));
                ui.c.text_in(dq, 0, &d, F::m(11.0, 600), pal::TEXT);
                ui.c.text_cut(q.x + 9.0, q.bottom() - 25.0, 18.0, q.w - 18.0, &when(*date), F::s(12.0, 650), pal::WHITE);
                if ui.click(idn("home-v", i), q) {
                    pick = Some(path.clone());
                }
            }
        }

        if let Some(p) = pick {
            // Lu sous les pilules de l'accueil (le même clip reste choisi dans Mes vidéos).
            self.home_play = true;
            self.pick(Some(p));
            if let Some((p, secs, audio, true)) = self.cur().map(|v| (v.path.clone(), v.secs, v.audio, v.video)) {
                self.player.open_playing(&p, secs, audio);
            }
        }
    }

    /// Clics de la pilule « pilote disponible » et boutons de la bande « pas en administrateur » : traités
    /// après la zone de clic de l'image, pour l'emporter sur elle.
    fn home_admin(&mut self, ui: &mut Ui, admin: Option<(R, &str, bool, f32)>, drv: Option<R>) {
        if let Some(q) = drv {
            if ui.click(id("home-drv"), q) {
                self.select_tab(Tab::Drivers);
            }
        }
        let Some((q, label, on, bw)) = admin else { return };
        let busy = self.admin_busy;
        let by = q.cy() - 15.0;
        let go = ui.btn(id("adm-go"), r(q.right() - 42.0 - bw, by, bw, 30.0), label, None, Btn::N.off(busy));
        let close = ui.wbtn(id("adm-x"), r(q.right() - 36.0, by, 30.0, 30.0), "x", false);
        if close {
            self.admin_note_closed = true;
        } else if go && on {
            self.send(Cmd::RelaunchAdmin);
        } else if go {
            self.admin_busy = true;
            self.send(Cmd::AdminMode(true));
        }
    }
}
