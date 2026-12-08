//! Variante « compacte » : barre du haut basse (état, jeu, Clip, REC), rail d'icônes étroit à gauche,
//! sous-onglets en petits onglets texte soulignés, et l'onglet « Accueil » : aperçu du clip choisi en haut,
//! liste dense des clips dessous (une ligne par clip, actions en icônes).
use crate::cmd::{Cmd, VideoAct};
use crate::front::{Front, Tab, bytes, dur, when};
use crate::front_b::dur_words;
use crate::gfx::{Col, F, R, md, pal, r, scene, text_w};
use crate::widgets::{Btn, Ui, id, idn};

/// Hauteur de la barre du haut (zone de glisser de la fenêtre) et largeur du rail de navigation.
pub const TOP_H: f32 = 40.0;
pub const RAIL_W: f32 = 56.0;
/// Rail : première case, hauteur d'une case, écart entre deux cases, filet avant Réglages.
pub const RAIL_Y0: f32 = 8.0;
pub const RAIL_CELL: f32 = 40.0;
pub const RAIL_GAP: f32 = 4.0;
pub const RAIL_SEP: f32 = 9.0;

/// « les 3 dernières minutes », « la dernière minute », « les 45 dernières secondes ».
fn last_words(s: u32) -> String {
    match s {
        60 => "la dernière minute".to_string(),
        s if s % 60 == 0 => format!("les {} dernières minutes", s / 60),
        s if s < 60 => format!("les {s} dernières secondes"),
        s => format!("les dernières {}", dur_words(s)),
    }
}

/// Entrées du rail : onglet, libellé (infobulle), icône, sous-onglets (en haut du contenu).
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

/// Case `i` du rail (coordonnées fenêtre).
pub fn rail_cell(i: usize) -> R {
    let y = TOP_H + RAIL_Y0 + i as f32 * (RAIL_CELL + RAIL_GAP) + if i >= 2 { RAIL_SEP } else { 0.0 };
    r(6.0, y, RAIL_W - 12.0, RAIL_CELL)
}

/// Largeur des capuchons d'un raccourci (« Ctrl+Suppr »).
fn keycaps_w(k: &str) -> f32 {
    let f = F::m(11.0, 600);
    let parts: Vec<&str> = k.split('+').collect();
    parts.iter().map(|p| text_w(p, f) + 9.0).sum::<f32>() + 3.0 * (parts.len() as f32 - 1.0)
}

/// Touches d'un raccourci dessinées en petits capuchons à partir de `x`. Renvoie le x de droite.
fn keycaps(ui: &mut Ui, x: f32, cy: f32, k: &str) -> f32 {
    let f = F::m(11.0, 600);
    let mut kx = x;
    for part in k.split('+') {
        let pw = text_w(part, f) + 9.0;
        let cap = r(kx, cy - 9.0, pw, 18.0);
        ui.c.rrect(r(cap.x, cap.y + 1.0, cap.w, cap.h), 4.0, pal::LINE2);
        ui.c.rrect(cap, 4.0, pal::RAISE);
        ui.c.text_in(cap, 0, part, f, pal::TEXT);
        kx += pw + 3.0;
    }
    kx - 3.0
}

/// Pilule d'information de la barre du haut.
fn pill(ui: &mut Ui, x: f32, y: f32, h: f32, w: f32) -> R {
    let q = r(x, y, w, h);
    ui.c.rrect(q, h / 2.0, pal::PANEL);
    ui.c.border(q, h / 2.0, 1.0, pal::LINE);
    q
}

/// Jeu d'un clip : son dossier, sauf s'il est rangé directement dans le dossier des vidéos.
fn game_of(path: &std::path::Path, out: &std::path::Path) -> String {
    match path.parent() {
        Some(p) if p != out => p.file_name().map_or(String::new(), |f| f.to_string_lossy().to_string()),
        _ => String::new(),
    }
}

/// Titre lisible d'un fichier de clip (sans extension).
fn title_of(name: &str) -> String {
    crate::library::clip_title(name.rsplit_once('.').map_or(name, |(a, _)| a)).to_string()
}

impl Front {
    /// Barre du haut, basse : logo, état de la capture, dernier jeu ; à droite Clip, REC et les boutons de fenêtre.
    pub fn v3_top_bar(&mut self, ui: &mut Ui, w: f32) {
        ui.c.rect(r(0.0, 0.0, w, TOP_H), pal::GROUND);
        ui.c.rect(r(0.0, TOP_H - 1.0, w, 1.0), pal::LINE);
        let (y, h) = (7.0, 26.0);
        crate::gfx::logo(ui.c, (RAIL_W - 18.0) / 2.0, 11.0, 18.0, 1.0, tiny_skia::Transform::identity());
        let mut x = RAIL_W + 2.0 + ui.c.text(RAIL_W + 2.0, 0.0, TOP_H, "Clipper", F::s(14.0, 700).ls(-0.02), pal::TEXT) + 14.0;
        // État : prêt / REC / pause, et ce qui est gardé.
        let (led, state, rest) = if self.recording {
            let s = self.rec_t0.elapsed().as_secs();
            self.wake_in(std::time::Duration::from_secs(1));
            (pal::REC, "REC".to_string(), format!("{:02}:{:02}", s / 60, s % 60))
        } else if self.cfg.clipping {
            (pal::OK, "Prêt".to_string(), format!("{} s · {}p{}", self.cfg.buffer_secs, self.cfg.clip.height, self.cfg.clip.fps))
        } else {
            (pal::OFF, "En pause".to_string(), "rien n'est gardé".to_string())
        };
        let (fb, fr) = (F::s(12.0, 650), F::s(12.0, 400));
        let pw = 26.0 + text_w(&state, fb) + 6.0 + text_w(&rest, fr) + 12.0;
        let q = pill(ui, x, y, h, pw);
        ui.led(q.x + 13.0, q.cy(), 7.0, led);
        let tx = q.x + 23.0 + ui.c.text(q.x + 23.0, q.y, h, &state, fb, pal::TEXT) + 6.0;
        ui.c.text(tx, q.y, h, &rest, fr, pal::TEXT3);
        if self.cfg.clipping && !self.recording {
            let tip = format!("Clipper garde {} en continu", last_words(self.cfg.buffer_secs));
            self.tooltip(ui, id("top-state"), q, &tip);
        }
        x = q.right() + 6.0;
        // Dernier jeu clippé, avec l'icône de son exe.
        let ip = (16.0 * ui.c.s).round() as u32;
        if self.game.as_ref().is_none_or(|(p, _)| *p != ip) {
            self.game = Some((ip, crate::gameicon::load(ip, pal::PANEL)));
        }
        if let Some((_, Some((name, icon)))) = &self.game {
            let nw = text_w(name, fb).min(160.0);
            let q = pill(ui, x, y, h, 10.0 + 16.0 + 7.0 + nw + 12.0);
            let iq = r(q.x + 10.0, q.y + 5.0, 16.0, 16.0);
            match icon {
                Some(img) => {
                    ui.c.blit(img.data(), img.width(), img.height(), iq.x, iq.y);
                    ui.c.corners(iq, 3.0, pal::PANEL);
                }
                None => ui.c.icon("b-clip", iq.x + 1.0, iq.y + 1.0, 14.0, pal::TEXT3),
            }
            ui.c.text_cut(iq.right() + 7.0, q.y, h, nw, name, fb, pal::TEXT);
        }

        // À droite, de droite à gauche : fermer, agrandir, réduire, puis REC et Clip.
        let (bw0, bh0) = (34.0, 28.0);
        let wy = (TOP_H - bh0) / 2.0;
        let mut rx = w - 1.0 - 6.0 - bw0;
        let q = r(rx, wy, bw0, bh0);
        if ui.wbtn(id("wClose"), q, "x", true) && self.closing.is_none() {
            self.flush();
            self.player.pause();
            self.closing = Some(ui.now);
        }
        self.tooltip(ui, id("wClose"), q, "Fermer");
        rx -= 2.0 + bw0;
        let q = r(rx, wy, bw0, bh0);
        if ui.wbtn(id("wMax"), q, if self.maximized { "restore" } else { "max" }, false) {
            self.toggle_max();
        }
        self.tooltip(ui, id("wMax"), q, if self.maximized { "Restaurer (F11)" } else { "Agrandir (F11)" });
        rx -= 2.0 + bw0;
        let q = r(rx, wy, bw0, bh0);
        if ui.wbtn(id("wMin"), q, "min", false) {
            self.send(Cmd::Minimize);
        }
        self.tooltip(ui, id("wMin"), q, "Réduire");
        rx -= 12.0;
        if self.cfg.clipping {
            let rec = if self.recording { "Arrêter" } else { "REC" };
            let st = if self.recording { Btn::D.sm() } else { Btn::N.sm() };
            let bw = Ui::btn_w(rec, true, st) + 4.0;
            rx -= bw;
            let q = r(rx, wy, bw, bh0);
            if ui.btn(id("top-rec"), q, rec, Some("rec"), st) {
                self.send(Cmd::Rec);
            }
            let tip = format!("Enregistre toute une partie ({})", self.hk[1].clone().unwrap_or_default());
            self.tooltip(ui, id("top-rec"), q, &tip);
            rx -= 6.0;
        }
        let (label, icon) = if self.cfg.clipping { ("Clip", "b-clip") } else { ("Activer", "check") };
        let bw = Ui::btn_w(label, true, Btn::P.sm()) + 8.0;
        rx -= bw;
        let q = r(rx, wy, bw, bh0);
        if ui.btn(id("top-clip"), q, label, Some(icon), Btn::P.sm()) {
            if self.cfg.clipping {
                self.send(Cmd::Clip);
            } else {
                self.set("clipping", serde_json::json!(true));
            }
        }
        let tip = if self.cfg.clipping { format!("Garde {} ({})", last_words(self.cfg.buffer_secs), self.hk[0].clone().unwrap_or_default()) } else { "Reprendre l'enregistrement en continu".into() };
        self.tooltip(ui, id("top-clip"), q, &tip);
    }

    /// Rail de navigation : colonne d'icônes à gauche, sous la barre du haut. Onglet actif : trait vertical.
    pub fn v3_rail(&mut self, ui: &mut Ui, h: f32) {
        ui.c.rect(r(0.0, TOP_H, RAIL_W, h - TOP_H), pal::GROUND);
        ui.c.rect(r(RAIL_W - 1.0, TOP_H, 1.0, h - TOP_H), pal::LINE);
        let (cur, drv) = (group(self.tab), self.drv.status == "update");
        let mut pick = None;
        for (i, (tab, label, icon, _)) in NAV.iter().enumerate() {
            let cell = rail_cell(i);
            if i == 2 {
                ui.c.rect(r(cell.x + 8.0, cell.y - RAIL_GAP - RAIL_SEP / 2.0 - 0.5, cell.w - 16.0, 1.0), pal::LINE);
            }
            let on = cur == Some(i);
            let hot = ui.hot(cell);
            if ui.click(idn("rail", i), cell) {
                pick = Some(*tab);
            }
            if on || hot {
                ui.c.rrect(cell, 8.0, if on { pal::RAISE } else { pal::RAISE.a(0.55) });
            }
            if on {
                ui.c.rrect(r(0.0, cell.y + 9.0, 3.0, cell.h - 18.0), 1.5, pal::SIGNAL);
            }
            let fg = if on { pal::SIGNAL } else if hot { pal::TEXT } else { pal::TEXT3 };
            ui.c.icon(icon, cell.cx() - 10.0, cell.cy() - 10.0, 20.0, fg);
            if *tab == Tab::Tools && drv {
                ui.led(cell.right() - 9.0, cell.y + 9.0, 7.0, pal::WARN);
            }
            let tip = if *tab == Tab::Tools && drv { format!("{label} · nouveau pilote") } else { label.to_string() };
            self.tooltip_side(ui, idn("rail", i), cell, &tip);
        }
        if let Some(t) = pick {
            self.select_tab(t);
        }
    }

    /// Sous-onglets (Réglages, Outils) : petits onglets texte soulignés en haut du corps. Renvoie le corps restant.
    pub fn v3_group_pills(&mut self, ui: &mut Ui, body: R) -> R {
        let Some(subs) = group(self.tab).map(|g| NAV[g].3).filter(|s| !s.is_empty()) else { return body };
        let (mut x, y, h) = (body.x + 20.0, body.y, 34.0);
        let f = F::s(12.5, 600);
        let mut pick = None;
        ui.c.rect(r(body.x, y, body.w, h), pal::GROUND.a(0.5));
        for (i, (t, label)) in subs.iter().enumerate() {
            let tw = text_w(label, f);
            let q = r(x - 8.0, y, tw + 16.0, h);
            let on = *t == self.tab;
            let hot = ui.hot(q);
            if ui.click(idn("pill", i) ^ id(label), q) {
                pick = Some(*t);
            }
            ui.c.text(x, y, h, label, f, if on { pal::TEXT } else if hot { pal::TEXT2 } else { pal::OFF });
            if on {
                ui.c.rect(r(x, y + h - 2.0, tw, 2.0), pal::SIGNAL);
            }
            if *t == Tab::Drivers && self.drv.status == "update" {
                ui.led(x + tw + 6.0, y + 11.0, 6.0, pal::WARN);
            }
            x += tw + 26.0;
        }
        ui.c.rect(r(body.x, y + h, body.w, 1.0), pal::LINE);
        if let Some(t) = pick {
            self.select_tab(t);
        }
        r(body.x, y + h + 1.0, body.w, body.bottom() - y - h - 1.0)
    }

    /// Miniature d'un clip dans `q` (image ou scène de repli), coins arrondis sur `bg`.
    fn v3_tile(&mut self, ui: &mut Ui, q: R, stem: &str, rad: f32, bg: Col) {
        let (pw, ph) = ((q.w * ui.c.s).round() as u32, (q.h * ui.c.s).round() as u32);
        match self.thumb(stem, pw, ph) {
            Some(img) => {
                ui.c.blit(img.data(), img.width(), img.height(), q.x, q.y);
                ui.c.corners(q, rad, bg);
            }
            None => scene(ui.c, q, rad),
        }
    }

    /// Lit un clip de la liste dans l'aperçu de l'accueil (le même clip reste choisi dans Vidéos).
    fn v3_home_open(&mut self, p: std::path::PathBuf) {
        self.home_play = true;
        self.pick(Some(p));
        if let Some((p, secs, audio, true)) = self.cur().map(|v| (v.path.clone(), v.secs, v.audio, v.video)) {
            self.player.open_playing(&p, secs, audio);
        }
    }

    pub fn v3_tab_home(&mut self, ui: &mut Ui, body: R) {
        if self.vids.is_none() && !self.home_asked {
            self.home_asked = true;
            self.send(Cmd::Videos);
        }
        let (x, w) = (body.x + 16.0, body.w - 32.0);
        let mut y = body.y + 12.0;
        let bottom = body.bottom() - 12.0;

        // Pas en administrateur : une ligne, qui ne cache rien. La croix la masque jusqu'au prochain lancement.
        if !self.elevated && !self.admin_note_closed {
            let on = self.cfg.admin_mode;
            let label = if on { "Relancer en administrateur" } else { "Activer" };
            let q = r(x, y, w, 32.0);
            ui.c.rrect(q, 8.0, pal::WARN.a(0.07));
            ui.c.border(q, 8.0, 1.0, pal::WARN.a(0.28));
            ui.c.icon("lock", q.x + 10.0, q.y + 9.0, 14.0, pal::WARN);
            let texts: [&str; 2] = if on {
                ["**Pas en administrateur :** Clipper n'a pas pu s'élever, le compteur FPS en jeu reste vide.", "**Pas en administrateur :** compteur FPS en jeu vide."]
            } else {
                ["**Mode limité :** sans droits administrateur, le compteur FPS en jeu reste vide.", "**Mode limité :** compteur FPS en jeu vide."]
            };
            let bw = Ui::btn_w(label, false, Btn::N.sm());
            let tw = q.w - 32.0 - bw - 46.0;
            // Texte long s'il tient sur une ligne, sinon sa version courte.
            let mut sp = md(texts[1], F::s(12.0, 400), pal::TEXT3, 600, pal::TEXT);
            let long = md(texts[0], F::s(12.0, 400), pal::TEXT3, 600, pal::TEXT);
            if ui.c.para(0.0, 0.0, tw, 18.0, &long, false) <= 18.5 {
                sp = long;
            }
            ui.c.para(q.x + 32.0, q.y + 7.0, tw, 18.0, &sp, true);
            let busy = self.admin_busy;
            let go = ui.btn(id("adm-go"), r(q.right() - 36.0 - bw, q.y + 4.0, bw, 24.0), label, None, Btn::N.sm().off(busy));
            let close = ui.wbtn(id("adm-x"), r(q.right() - 30.0, q.y + 4.0, 24.0, 24.0), "x", false);
            if close {
                self.admin_note_closed = true;
            } else if go && on {
                self.send(Cmd::RelaunchAdmin);
            } else if go {
                self.admin_busy = true;
                self.send(Cmd::AdminMode(true));
            }
            y += 32.0 + 10.0;
        }

        type Row = (std::path::PathBuf, String, String, bool, f64, u64, u64);
        let all: Vec<Row> = self.vids.as_ref().map_or(vec![], |l| l.iter().map(|v| (v.path.clone(), v.stem.clone(), v.name.clone(), v.rec, v.secs, v.date, v.bytes)).collect());
        let key = self.hk[0].clone().unwrap_or_else(|| "Alt+X".into());

        // Clip lu jusqu'au bout : retour à l'aperçu de base (avant : la dernière image restait figée).
        let t = &self.player.t;
        if self.home_play && !t.playing && t.dur > 0.0 && self.player.pos() >= t.dur - 0.1 {
            self.home_play = false;
        }
        // Clip de l'aperçu : celui choisi dans la liste, sinon le dernier.
        let sel = self.v_sel.clone().and_then(|p| all.iter().position(|v| v.0 == p)).or((!all.is_empty()).then_some(0));
        let playing = self.home_play && sel.is_some_and(|i| self.v_sel.as_ref() == Some(&all[i].0));
        if self.home_play && !playing {
            self.home_play = false;
        }

        // ---------- aperçu du clip choisi, en haut ----------
        let avail = bottom - y;
        let ph = if playing { (avail * 0.62).clamp(220.0, 520.0) } else { (avail * 0.44).clamp(196.0, 330.0) };
        let panel = r(x, y, w, ph);
        ui.c.rrect(panel, 12.0, pal::PANEL);
        ui.c.border(panel, 12.0, 1.0, pal::LINE);
        let line_h = 34.0;
        let vh = ph - 20.0 - line_h;
        let vq = if playing { r(panel.x + 10.0, panel.y + 10.0, panel.w - 20.0, vh) } else { r(panel.x + 10.0, panel.y + 10.0, (vh * 16.0 / 9.0).round(), vh) };
        let dx = vq.right() + 18.0;
        let dw = panel.right() - 16.0 - dx;
        match sel.map(|i| all[i].clone()) {
            Some(_) if playing => {
                self.player_view(ui, vq, 8.0);
                let xq = r(vq.right() - 8.0 - 28.0, vq.y + 8.0, 28.0, 28.0);
                ui.c.rrect(xq, 14.0, Col(10, 9, 18, 200));
                if ui.wbtn(id("home-stop"), xq, "x", false) {
                    self.player.pause();
                    self.home_play = false;
                }
                self.tooltip(ui, id("home-stop"), xq, "Revenir à l'aperçu");
            }
            Some((path, stem, name, rec, secs, date, size)) => {
                let hot = ui.hot(vq);
                self.v3_tile(ui, vq, &stem, 8.0, pal::PANEL);
                ui.c.border(vq, 8.0, 1.0, if hot { pal::LINE2 } else { pal::LINE });
                let bw = self.badge(ui, vq.x + 8.0, vq.y + 8.0, rec);
                self.game_tag(ui, vq.x + 12.0 + bw, vq.y + 8.0, &path);
                // Bouton lecture au centre de l'image.
                ui.c.circle(vq.cx(), vq.cy(), 20.0, Col(10, 9, 18, if hot { 220 } else { 170 }));
                ui.c.icon("play", vq.cx() - 9.0, vq.cy() - 10.0, 20.0, pal::WHITE);
                if ui.click(id("home-img"), vq) {
                    self.v3_home_open(path.clone());
                }
                if self.del_box && self.v_sel.as_ref() == Some(&path) {
                    // Suppression demandée ici : la même confirmation que dans Vidéos, à droite de l'image.
                    self.del_confirm(ui, dx, vq.y, dw.min(460.0), 1);
                } else {
                    let mut dy = vq.y + 2.0;
                    ui.c.text(dx, dy, 16.0, if sel == Some(0) { "DERNIER CLIP" } else { "CLIP CHOISI" }, F::s(10.5, 650).ls(0.08), pal::SIGNAL);
                    dy += 20.0;
                    ui.c.text_cut(dx, dy, 26.0, dw, &title_of(&name), F::s(18.0, 700).ls(-0.02), pal::TEXT);
                    dy += 30.0;
                    let game = game_of(&path, &self.cfg.out_dir);
                    let mut meta = format!("{} · {} · {}", when(date), dur(secs), bytes(size));
                    if !game.is_empty() && game != title_of(&name) {
                        meta = format!("{game} · {meta}");
                    }
                    ui.c.text_cut(dx, dy, 18.0, dw, &meta, F::s(12.0, 400), pal::TEXT3);
                    dy += 18.0;
                    // Actions : en bas de la colonne, alignées sur le bas de l'image.
                    let by = (vq.bottom() - 30.0).max(dy + 10.0);
                    let acts = [("Lire", "play", Btn::P.sm()), ("Pour Discord", "dl", Btn::N.sm()), ("Vertical", "screen", Btn::N.sm()), ("Supprimer", "trash", Btn::N.sm())];
                    let full: f32 = acts.iter().map(|(l, _, s)| Ui::btn_w(l, true, *s) + 4.0 + 6.0).sum::<f32>() - 6.0;
                    let icons_only = full > dw;
                    let mut bx = dx;
                    let mut act = None;
                    for (i, (label, icon, st)) in acts.into_iter().enumerate() {
                        let shown = if icons_only && i > 0 { "" } else { label };
                        let bw = if shown.is_empty() { 30.0 } else { Ui::btn_w(shown, true, st) + 4.0 };
                        let q = r(bx, by, bw, 28.0);
                        if ui.btn(idn("hero", i), q, shown, Some(icon), st) {
                            act = Some(i);
                        }
                        if shown.is_empty() {
                            self.tooltip(ui, idn("hero", i), q, label);
                        }
                        bx += bw + 6.0;
                    }
                    match act {
                        Some(0) => self.v3_home_open(path.clone()),
                        Some(1) => self.send(Cmd::Video(VideoAct::Discord(10_000_000), path.clone())),
                        Some(2) => self.send(Cmd::Video(VideoAct::Vertical(true), path.clone())),
                        Some(_) => {
                            // Ce clip seul (pas une sélection de Vidéos), puis confirmation selon les réglages.
                            (self.v_sel, self.home_play) = (Some(path.clone()), false);
                            self.v_multi.clear();
                            self.ask_delete();
                        }
                        None => {}
                    }
                }
            }
            None => {
                ui.c.rrect(vq, 8.0, pal::WELL);
                ui.c.icon("video", vq.cx() - 14.0, vq.cy() - 14.0, 28.0, pal::LINE2);
                let t = if self.vids.is_none() {
                    "Chargement des vidéos…".to_string()
                } else if self.cfg.clipping {
                    format!("Aucun clip pour l'instant. En jeu, appuie sur **{key}** : {} deviennent une vidéo, ici.", last_words(self.cfg.buffer_secs))
                } else {
                    "Clipper est en pause : rien n'est enregistré. Le bouton **Activer**, en haut, relance l'enregistrement en continu.".to_string()
                };
                let sp = md(&t, F::s(13.5, 400), pal::TEXT3, 600, pal::TEXT);
                let th = ui.c.para(0.0, 0.0, dw, 21.0, &sp, false);
                ui.c.para(dx, vq.y + ((vq.h - th) / 2.0).max(0.0), dw, 21.0, &sp, true);
            }
        }

        // ---------- raccourcis : une ligne en bas de l'aperçu ----------
        let ly = panel.bottom() - line_h;
        ui.c.rect(r(panel.x + 1.0, ly, panel.w - 2.0, 1.0), pal::LINE);
        let items: [(&str, Option<String>); 5] = [
            ("Clip", self.hk[0].clone()),
            ("REC", self.hk[1].clone()),
            ("Marque-page", self.hk[5].clone()),
            ("Barre en jeu", self.hk[2].clone()),
            ("FPS", self.hk[3].clone()),
        ];
        let lf = F::s(12.0, 500);
        let mut kx = panel.x + 16.0;
        let kcy = ly + line_h / 2.0;
        let right = panel.right() - 16.0;
        for (label, k) in items.iter() {
            let Some(k) = k else { continue };
            let need = text_w(label, lf) + 7.0 + keycaps_w(k);
            if kx + need > right {
                break;
            }
            kx += ui.c.text(kx, ly, line_h, label, lf, pal::TEXT3) + 7.0;
            kx = keycaps(ui, kx, kcy, k) + 18.0;
        }

        // ---------- liste des clips ----------
        y = panel.bottom() + 12.0;
        let head_h = 24.0;
        let mut hx = x + ui.c.text(x, y, head_h, "Clips", F::s(14.0, 700), pal::TEXT) + 8.0;
        if let Some(n) = self.vids.as_ref().map(|v| v.len()) {
            hx += ui.c.text(hx, y, head_h, &n.to_string(), F::m(12.0, 500), pal::OFF) + 12.0;
        }
        // À droite : pilote à jour, tout voir, ouvrir le dossier.
        let mut ax = x + w;
        let lnk = F::s(12.0, 600);
        for (i, label) in ["Ouvrir le dossier", "Tout voir"].into_iter().enumerate() {
            let aw = text_w(label, lnk);
            ax -= aw;
            let aq = r(ax, y, aw, head_h);
            let hot = ui.hot(aq);
            if ui.click(idn("home-a", i), aq) {
                if i == 1 {
                    self.select_tab(Tab::Videos);
                } else {
                    let p = self.cfg.out_dir.clone();
                    self.send(Cmd::Video(VideoAct::OpenFolder, p));
                }
            }
            ui.c.text(aq.x, aq.y, aq.h, label, lnk, if hot { pal::SIGNAL_TEXT } else if i == 1 { pal::SIGNAL } else { pal::TEXT3 });
            ax -= 18.0;
        }
        if self.drv.status == "update" {
            let v = format!("Pilote {} disponible", self.drv.latest);
            let aw = 22.0 + text_w(&v, lnk) + 10.0;
            ax -= aw;
            let aq = r(ax, y, aw, head_h);
            let hot = ui.hot(aq);
            ui.c.rrect(aq, 12.0, if hot { pal::WARN.a(0.16) } else { pal::WARN.a(0.09) });
            ui.led(aq.x + 12.0, aq.cy(), 6.0, pal::WARN);
            ui.c.text(aq.x + 22.0, aq.y, aq.h, &v, lnk, pal::TEXT);
            if ui.click(id("home-drv"), aq) {
                self.select_tab(Tab::Drivers);
            }
            ax -= 14.0;
        }
        if let Some(free) = self.free.get(&self.cfg.out_dir) {
            let t = format!("{} libres", bytes(*free));
            if hx + text_w(&t, F::s(12.0, 400)) < ax {
                ui.c.text(hx, y, head_h, &t, F::s(12.0, 400), pal::OFF);
            }
        }
        y += head_h + 6.0;

        // Une ligne par clip, autant qu'il en tient ; « Tout voir » mène à Vidéos.
        let rh = 40.0;
        let n = ((bottom - y) / rh).floor().max(0.0) as usize;
        let mut open = None;
        let out_dir = self.cfg.out_dir.clone();
        for (i, (path, stem, name, rec, secs, date, size)) in all.iter().take(n).enumerate() {
            let q = r(x, y + i as f32 * rh, w, rh - 2.0);
            let on = sel == Some(i);
            let hot = ui.hot(q);
            if on || hot {
                ui.c.rrect(q, 7.0, if on { pal::RAISE } else { pal::PANEL });
            }
            if on {
                ui.c.rrect(r(q.x, q.y + 9.0, 2.0, q.h - 18.0), 1.0, pal::SIGNAL);
            }
            // Actions en icônes, à droite : lire, Discord, vertical, supprimer.
            let acts = [("play", "Lire"), ("dl", "Pour Discord"), ("screen", "Vertical"), ("trash", "Supprimer")];
            let icons_x = q.right() - 4.0 - acts.len() as f32 * 30.0;
            let mut act = None;
            for (j, (icon, tip)) in acts.iter().enumerate() {
                let bq = r(icons_x + j as f32 * 30.0, q.y + (q.h - 28.0) / 2.0, 28.0, 28.0);
                let wid = idn("row-act", i * 8 + j);
                if ui.wbtn(wid, bq, icon, j == 3) {
                    act = Some(j);
                }
                self.tooltip(ui, wid, bq, tip);
            }
            // Miniature, puis nom et jeu ; colonnes durée, taille, date calées à droite.
            let tq = r(q.x + 10.0, q.y + 4.0, 53.0, 30.0);
            self.v3_tile(ui, tq, stem, 4.0, if on { pal::RAISE } else if hot { pal::PANEL } else { pal::BODY });
            if *rec {
                ui.led(tq.right() - 6.0, tq.y + 6.0, 6.0, pal::REC);
            }
            let (cf, mf) = (F::s(12.0, 400), F::m(12.0, 500));
            let (date_w, size_w, dur_w) = (118.0, 76.0, 66.0);
            let wide = icons_x - tq.right() > 260.0 + date_w + size_w + dur_w;
            let mut cx = icons_x - 14.0;
            if wide {
                cx -= date_w;
                ui.c.text_cut(cx, q.y, q.h, date_w, &when(*date), cf, pal::TEXT3);
                cx -= size_w;
                ui.c.text_cut(cx, q.y, q.h, size_w - 10.0, &bytes(*size), mf, pal::TEXT3);
            }
            cx -= dur_w;
            ui.c.text_cut(cx, q.y, q.h, dur_w - 10.0, &dur(*secs), mf, pal::TEXT2);
            let nx = tq.right() + 12.0;
            let nw = cx - 12.0 - nx;
            let game = game_of(path, &out_dir);
            // Titre déjà égal au jeu (« VALORANT 07-12-2026 22h38 ») : sous-titre = Clip ou REC, pas le jeu en double.
            let game = if !game.is_empty() && game != title_of(name) { game } else if *rec { "REC".to_string() } else { "Clip".to_string() };
            ui.c.text_cut(nx, q.y + 3.0, 17.0, nw, &title_of(name), F::s(12.5, 600), if on { pal::TEXT } else { pal::TEXT2 });
            let sub = if wide { game } else { format!("{game} · {} · {}", bytes(*size), when(*date)) };
            ui.c.text_cut(nx, q.y + 19.0, 16.0, nw, &sub, F::s(11.5, 400), pal::OFF);
            match act {
                Some(0) => open = Some(path.clone()),
                Some(1) => self.send(Cmd::Video(VideoAct::Discord(10_000_000), path.clone())),
                Some(2) => self.send(Cmd::Video(VideoAct::Vertical(true), path.clone())),
                Some(_) => {
                    self.pick(Some(path.clone()));
                    self.home_play = false;
                    self.v_multi.clear();
                    self.ask_delete();
                }
                None => {
                    if ui.click(idn("row", i), r(q.x, q.y, icons_x - q.x, q.h)) && !on {
                        self.home_play = false;
                        self.player.pause();
                        self.pick(Some(path.clone()));
                    }
                }
            }
        }
        if let Some(p) = open {
            self.v3_home_open(p);
        }
    }
}

impl Front {
    /// Apparence « Rail d'icônes » : rail étroit à gauche, barre de titre fine, corps à droite jusqu'en bas.
    pub fn v3_layout(&mut self, ui: &mut Ui, w: f32, h: f32) {
        ui.s.foot = 0.0;
        self.v3_top_bar(ui, w);
        self.drag_zone(ui, TOP_H, &[]);
        let body = self.v3_group_pills(ui, r(RAIL_W, TOP_H, w - RAIL_W - 1.0, h - TOP_H - 1.0));
        if self.tab == Tab::Home {
            self.v3_tab_home(ui, body);
        } else {
            self.tab_body(ui, body);
        }
        self.v3_rail(ui, h);
    }
}