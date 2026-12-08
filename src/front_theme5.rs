//! Barre du haut « studio » : logo, onglets en texte soulignés (Clips, Réglages, FPS, Outils), état de la
//! capture, Clip, REC et boutons de fenêtre. Plus la colonne des sous-onglets de Réglages et Outils.
use crate::cmd::Cmd;
use crate::front::{Front, Tab};
use crate::front_b::dur_words;
use crate::gfx::{F, R, pal, r, text_w};
use crate::widgets::{Btn, Ui, id, idn};

/// Hauteur de la barre du haut (zone de glisser de la fenêtre).
pub const TOP_H: f32 = 56.0;

/// « les 3 dernières minutes », « la dernière minute », « les 45 dernières secondes ».
fn last_words(s: u32) -> String {
    match s {
        60 => "la dernière minute".to_string(),
        s if s % 60 == 0 => format!("les {} dernières minutes", s / 60),
        s if s < 60 => format!("les {s} dernières secondes"),
        s => format!("les dernières {}", dur_words(s)),
    }
}

/// Onglets de la barre du haut : onglet d'entrée, libellé, sous-onglets (colonne de gauche).
pub const NAV: [(Tab, &str, &[(Tab, &str)]); 5] = [
    (Tab::Videos, "Clips", &[]),
    (Tab::Clip, "Réglages", &[(Tab::Clip, "Capture"), (Tab::Audio, "Son"), (Tab::Advanced, "Raccourcis et système")]),
    (Tab::Stats, "FPS", &[]),
    (Tab::Tools, "Outils", &[(Tab::Tools, "Nettoyage"), (Tab::Drivers, "Pilotes")]),
    (Tab::Look, "Apparence", &[]),
];

/// Groupe (onglet du haut) d'un onglet. L'ancien Accueil fait partie de Clips.
pub fn group(t: Tab) -> Option<usize> {
    let t = if t == Tab::Home { Tab::Videos } else { t };
    NAV.iter().position(|(tab, _, subs)| *tab == t || subs.iter().any(|(s, _)| *s == t))
}

fn tab_font() -> F {
    F::s(14.0, 600)
}

/// Zones cliquables des onglets du haut, de gauche à droite (aussi lues par le test du clic).
pub fn tab_rects() -> Vec<(Tab, R)> {
    let mut x = 46.0 + text_w("Clipper", F::s(15.5, 700).ls(-0.02)) + 22.0;
    NAV.iter()
        .map(|(t, label, _)| {
            let q = r(x, 0.0, text_w(label, tab_font()) + 28.0, TOP_H);
            x = q.right();
            (*t, q)
        })
        .collect()
}

/// Largeur de la colonne des sous-onglets : plus étroite en petite fenêtre.
fn nav_w(body_w: f32) -> f32 {
    (body_w - 900.0).clamp(150.0, 200.0).floor()
}

/// Touches d'un raccourci (« Ctrl+Suppr ») dessinées en capuchons, alignées à droite sur `right`.
/// Renvoie le x de gauche.
pub(crate) fn keycaps(ui: &mut Ui, right: f32, cy: f32, k: &str) -> f32 {
    let f = F::m(11.5, 600);
    let parts: Vec<&str> = k.split('+').collect();
    let widths: Vec<f32> = parts.iter().map(|p| text_w(p, f).max(8.0) + 10.0).collect();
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

impl Front {
    /// Barre du haut : logo et onglets à gauche ; état, Clip, REC et boutons de fenêtre à droite.
    pub fn v5_top_bar(&mut self, ui: &mut Ui, w: f32) {
        ui.c.rect(r(0.0, TOP_H - 1.0, w, 1.0), pal::LINE);
        crate::gfx::logo(ui.c, 18.0, 18.0, 20.0, 1.0, tiny_skia::Transform::identity());
        ui.c.text(46.0, 0.0, TOP_H, "Clipper", F::s(15.5, 700).ls(-0.02), pal::TEXT);

        // ---------- onglets ----------
        let tabs = tab_rects();
        let cur = group(self.tab);
        let drv = self.drv.status == "update";
        let mut pick = None;
        for (i, (t, q)) in tabs.iter().enumerate() {
            let on = cur == Some(i);
            let hot = ui.hot(*q);
            if ui.click(idn("top-tab", i), *q) {
                pick = Some(*t);
            }
            let label = NAV[i].1;
            let tw = text_w(label, tab_font());
            let tx = q.x + 14.0;
            ui.c.text(tx, 0.0, TOP_H, label, tab_font(), if on { pal::TEXT } else if hot { pal::TEXT2 } else { pal::TEXT3 });
            if on {
                ui.c.rrect(r(tx, TOP_H - 3.0, tw, 3.0), 1.5, pal::SIGNAL);
            } else if hot {
                ui.c.rrect(r(tx, TOP_H - 2.0, tw, 2.0), 1.0, pal::LINE2);
            }
            if *t == Tab::Tools && drv {
                ui.led(tx + tw + 6.0, TOP_H / 2.0 - 7.0, 7.0, pal::WARN);
            }
        }
        let tabs_end = tabs.last().map_or(0.0, |(_, q)| q.right());
        if let Some(t) = pick {
            self.select_tab(t);
        }

        // ---------- à droite, de droite à gauche : fermer, agrandir, réduire, REC, Clip ----------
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
        rx -= 6.0;
        ui.c.rect(r(rx, 16.0, 1.0, TOP_H - 32.0), pal::LINE);
        rx -= 10.0;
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

        // ---------- état de la capture, calé contre Clip ----------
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
        let room = rx - 12.0 - (tabs_end + 16.0);
        let full = 28.0 + text_w(&state, fb) + 7.0 + text_w(&rest, fr) + 14.0;
        let short = 28.0 + text_w(&state, fb) + 14.0;
        let (pw, with_state, with_rest) = if full <= room {
            (full, true, true)
        } else if short <= room {
            (short, true, false)
        } else {
            (30.0, false, false)
        };
        if pw <= room {
            let (y, h) = (13.0, 30.0);
            let q = r(rx - 12.0 - pw, y, pw, h);
            ui.c.rrect(q, h / 2.0, pal::PANEL);
            ui.c.border(q, h / 2.0, 1.0, pal::LINE);
            ui.c.circle(q.x + 15.0, q.cy(), 7.0, led.a(0.18));
            ui.led(q.x + 15.0, q.cy(), 8.0, led);
            if with_state {
                let tx = q.x + 28.0 + ui.c.text(q.x + 28.0, q.y, h, &state, fb, pal::TEXT) + 7.0;
                if with_rest {
                    ui.c.text(tx, q.y, h, &rest, fr, pal::TEXT3);
                }
            }
            let tip = format!("{state} · {rest}");
            self.tooltip(ui, id("top-state"), q, &tip);
            // Dernier jeu clippé, avec l'icône de son exe : seulement s'il reste la place.
            let ip = (18.0 * ui.c.s).round() as u32;
            if self.game.as_ref().is_none_or(|(p, _)| *p != ip) {
                self.game = Some((ip, crate::gameicon::load(ip, pal::PANEL)));
            }
            if let Some((_, Some((name, icon)))) = &self.game {
                let nw = text_w(name, fb).min(160.0);
                let gw = 12.0 + 18.0 + 8.0 + nw + 14.0;
                if room - pw - 8.0 >= gw {
                    let g = r(q.x - 8.0 - gw, y, gw, h);
                    ui.c.rrect(g, h / 2.0, pal::PANEL);
                    ui.c.border(g, h / 2.0, 1.0, pal::LINE);
                    let iq = r(g.x + 12.0, g.y + 6.0, 18.0, 18.0);
                    match icon {
                        Some(img) => {
                            ui.c.blit(img.data(), img.width(), img.height(), iq.x, iq.y);
                            ui.c.corners(iq, 4.0, pal::PANEL);
                        }
                        None => ui.c.icon("b-clip", iq.x + 1.0, iq.y + 1.0, 16.0, pal::TEXT3),
                    }
                    ui.c.text_cut(iq.right() + 8.0, g.y, h, nw, name, fb, pal::TEXT);
                }
            }
        }
    }

    /// Colonne des sous-onglets (Réglages, Outils) à gauche du corps. Renvoie le corps restant.
    pub fn v5_side_nav(&mut self, ui: &mut Ui, body: R) -> R {
        let Some(g) = group(self.tab).filter(|g| !NAV[*g].2.is_empty()) else { return body };
        let subs = NAV[g].2;
        let nw = nav_w(body.w);
        let col = r(body.x, body.y, nw, body.h);
        ui.c.rect(col, pal::WELL);
        ui.c.rect(r(col.right() - 1.0, col.y, 1.0, col.h), pal::LINE);
        ui.sc(col.x + 20.0, col.y + 18.0, 16.0, NAV[g].1, pal::OFF, 600);
        let mut y = col.y + 46.0;
        let avail = nw - 16.0 - 30.0;
        let mut pick = None;
        for (i, (t, label)) in subs.iter().enumerate() {
            let on = *t == self.tab;
            let f = F::s(13.5, if on { 600 } else { 500 });
            let measure = vec![crate::gfx::Span { t: label.to_string(), f: F::s(13.5, 600), c: pal::TEXT }];
            let th = ui.c.para(0.0, 0.0, avail, 19.0, &measure, false);
            let q = r(col.x + 8.0, y, nw - 16.0, th + 20.0);
            let hot = ui.hot(q);
            if ui.click(idn("side", i) ^ id(label), q) {
                pick = Some(*t);
            }
            if on {
                ui.c.rrect(q, 8.0, pal::RAISE);
                ui.c.rrect(r(q.x, q.y + 9.0, 3.0, q.h - 18.0), 1.5, pal::SIGNAL);
            } else if hot {
                ui.c.rrect(q, 8.0, pal::RAISE.a(0.5));
            }
            let sp = vec![crate::gfx::Span { t: label.to_string(), f, c: if on { pal::TEXT } else if hot { pal::TEXT2 } else { pal::TEXT3 } }];
            ui.c.para(q.x + 16.0, q.y + 10.0, avail, 19.0, &sp, true);
            if *t == Tab::Drivers && self.drv.status == "update" {
                ui.led(q.right() - 12.0, q.cy(), 7.0, pal::WARN);
            }
            y += q.h + 4.0;
        }
        if let Some(t) = pick {
            self.select_tab(t);
        }
        r(col.right(), body.y, body.w - nw, body.h)
    }
}

impl Front {
    /// Apparence « Clips d'abord » : pas d'accueil, la vue Clips (lecteur en grand) ouvre la fenêtre ;
    /// sous-onglets en colonne à gauche, corps jusqu'en bas.
    pub fn v5_layout(&mut self, ui: &mut Ui, w: f32, h: f32) {
        ui.s.foot = 0.0;
        if self.tab == Tab::Home {
            self.tab = Tab::Videos;
        }
        self.v5_top_bar(ui, w);
        self.drag_zone(ui, TOP_H, &[]);
        let body = self.v5_side_nav(ui, r(1.0, TOP_H, w - 2.0, h - TOP_H - 1.0));
        if self.tab == Tab::Videos {
            self.v5_tab_videos(ui, body);
        } else {
            self.tab_body(ui, body);
        }
    }
}