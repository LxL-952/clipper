//! Barre du haut (logo, onglets segmentés au centre, état, Clip, REC, boutons de fenêtre), sous-onglets en
//! pilules, et l'onglet « Accueil » : une galerie en grille (le dernier clip en 2×2, les autres en 1×1),
//! avec un bandeau compact de raccourcis au-dessus.
use crate::cmd::{Cmd, VideoAct};
use crate::front::{Front, Tab, bytes, dur, when};
use crate::front_b::dur_words;
use crate::gfx::{Col, F, R, md, pal, r, scene, text_w};
use crate::widgets::{Btn, Ui, id, idn};

/// Hauteur de la barre du haut. Plus rien ne flotte en bas : les zones défilantes n'ont pas de marge.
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

/// Onglets de la barre du haut : onglet, libellé, icône, sous-onglets (pilules en haut de l'onglet).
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

/// Largeur des touches d'un raccourci dessinées par `keycaps`.
fn caps_w(k: &str) -> f32 {
    let f = F::m(11.5, 600);
    let parts: Vec<&str> = k.split('+').collect();
    parts.iter().map(|p| text_w(p, f) + 10.0).sum::<f32>() + 3.0 * (parts.len() as f32 - 1.0)
}

/// Touches d'un raccourci (« Ctrl+Suppr ») dessinées en capuchons, alignées à droite sur `right`.
/// Renvoie le x de gauche.
fn keycaps(ui: &mut Ui, right: f32, cy: f32, k: &str) -> f32 {
    let f = F::m(11.5, 600);
    let mut kx = right - caps_w(k);
    let left = kx;
    for part in k.split('+') {
        let pw = text_w(part, f) + 10.0;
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

/// Actions d'une carte : Lire, Pour Discord, Vertical, Supprimer.
const ACTS: [(&str, &str); 4] = [("Lire", "play"), ("Pour Discord", "dl"), ("Vertical", "screen"), ("Supprimer", "trash")];

/// Une ligne d'un clip de la galerie.
type Item = (std::path::PathBuf, String, String, bool, f64, u64, u64);

impl Front {
    /// Barre du haut : logo à gauche, onglets segmentés au centre, état, Clip, REC et boutons de fenêtre à
    /// droite. Renvoie le cadre des onglets (pas de glisser de fenêtre dessus).
    pub fn v2_top_bar(&mut self, ui: &mut Ui, w: f32) -> R {
        crate::gfx::logo(ui.c, 18.0, 18.0, 20.0, 1.0, tiny_skia::Transform::identity());
        let left = 46.0 + ui.c.text(46.0, 0.0, TOP_H, "Clipper", F::s(15.5, 700).ls(-0.02), pal::TEXT) + 20.0;
        ui.c.rect(r(1.0, TOP_H - 1.0, w - 2.0, 1.0), pal::LINE);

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
        rx -= 14.0;
        ui.c.rect(r(rx, wy + 6.0, 1.0, 20.0), pal::LINE);
        rx -= 14.0;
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
        rx -= 10.0;

        // État de la capture (prêt / REC / pause), et ce qui est gardé si la place le permet.
        let (led, state, rest) = if self.recording {
            let s = self.rec_t0.elapsed().as_secs();
            self.wake_in(std::time::Duration::from_secs(1));
            (pal::REC, "REC".to_string(), format!("{:02}:{:02}", s / 60, s % 60))
        } else if self.cfg.clipping {
            (pal::OK, "Prêt".to_string(), format!("{} s · {}p{}", self.cfg.buffer_secs, self.cfg.clip.height, self.cfg.clip.fps))
        } else {
            (pal::OFF, "En pause".to_string(), String::new())
        };
        let (fb, fr) = (F::s(12.5, 650), F::s(12.5, 400));
        let short = 27.0 + text_w(&state, fb) + 13.0;
        let full = if rest.is_empty() { short } else { short + 7.0 + text_w(&rest, fr) };

        // Onglets segmentés : avec icônes si la place le permet, centrés sur la fenêtre si possible.
        let fnav = F::s(13.0, 600);
        let (pad, ic) = (3.0, 22.0);
        let words: Vec<f32> = NAV.iter().map(|n| text_w(n.1, fnav) + 26.0).collect();
        let bare = words.iter().sum::<f32>() + 2.0 * pad;
        let room = |pw: f32| rx - pw - 16.0 - left - 16.0;
        // En REC, le compteur passe avant les icônes des onglets.
        let order = if self.recording { [(full, true), (full, false), (short, true), (short, false)] } else { [(full, true), (short, true), (full, false), (short, false)] };
        let (pw, icons) = order
            .into_iter()
            .find(|&(pw, ic_on)| room(pw) >= bare + if ic_on { ic * NAV.len() as f32 } else { 0.0 })
            .unwrap_or((short, false));
        let q = pill(ui, rx - pw, (TOP_H - 30.0) / 2.0, 30.0, pw);
        ui.c.circle(q.x + 15.0, q.cy(), 7.0, led.a(0.18));
        ui.led(q.x + 15.0, q.cy(), 8.0, led);
        let tx = q.x + 27.0 + ui.c.text(q.x + 27.0, q.y, q.h, &state, fb, pal::TEXT) + 7.0;
        if pw > short {
            ui.c.text(tx, q.y, q.h, &rest, fr, pal::TEXT3);
        }
        let tip = if self.recording || !self.cfg.clipping { String::new() } else { format!("{} s gardées en continu, {}p à {} i/s", self.cfg.buffer_secs, self.cfg.clip.height, self.cfg.clip.fps) };
        if !tip.is_empty() {
            self.tooltip(ui, id("top-state"), q, &tip);
        }
        let right = q.x - 16.0;

        let nw = bare + if icons { ic * NAV.len() as f32 } else { 0.0 };
        let nx = ((w - nw) / 2.0).min(right - nw).max(left).round();
        let nav = r(nx, (TOP_H - 38.0) / 2.0, nw, 38.0);
        ui.c.rrect(nav, 11.0, pal::PANEL);
        ui.c.border(nav, 11.0, 1.0, pal::LINE);
        let (cur, drv) = (group(self.tab), self.drv.status == "update");
        let mut cx = nav.x + pad;
        let mut pick = None;
        self.nav_hit.clear();
        for (i, (tab, label, icon, _)) in NAV.iter().enumerate() {
            let cell = r(cx, nav.y + pad, words[i] + if icons { ic } else { 0.0 }, nav.h - 2.0 * pad);
            self.nav_hit.push((*tab, cell));
            let on = cur == Some(i);
            let hot = ui.hot(cell);
            if ui.click(idn("nav", i), cell) {
                pick = Some(*tab);
            }
            if on {
                ui.c.rrect(cell, 8.0, pal::RAISE);
                ui.c.border(cell, 8.0, 1.0, pal::LINE2);
            } else if hot {
                ui.c.rrect(cell, 8.0, pal::RAISE.a(0.5));
            }
            let fg = if on { pal::TEXT } else if hot { pal::TEXT2 } else { pal::TEXT3 };
            let mut lx = cell.x + 13.0;
            if icons {
                ui.c.icon(icon, lx, cell.cy() - 8.0, 16.0, if on { pal::SIGNAL } else { fg });
                lx += ic;
            }
            ui.c.text(lx, cell.y, cell.h, label, F::s(13.0, if on { 600 } else { 500 }), fg);
            if *tab == Tab::Tools && drv {
                ui.led(cell.right() - 5.0, cell.y + 5.0, 7.0, pal::WARN);
            }
            cx = cell.right();
        }
        if let Some(t) = pick {
            self.select_tab(t);
        }
        nav
    }

    /// Sous-onglets en pilules (Réglages, Outils) en haut du corps. Renvoie le corps restant.
    pub fn v2_group_pills(&mut self, ui: &mut Ui, body: R) -> R {
        let Some(subs) = group(self.tab).map(|g| NAV[g].3).filter(|s| !s.is_empty()) else { return body };
        let (mut x, y, h) = (body.x + 20.0, body.y + 10.0, 32.0);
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
        // 8 px sous les pilules : le haut des panneaux ne les touche plus.
        r(body.x, y + h + 8.0, body.w, body.bottom() - y - h - 8.0)
    }

    /// Miniature d'un clip dans `q` (image ou scène de repli), coins arrondis sur `bg`.
    fn v2_tile(&mut self, ui: &mut Ui, q: R, stem: &str, rad: f32, bg: Col) {
        let (pw, ph) = ((q.w * ui.c.s).round() as u32, (q.h * ui.c.s).round() as u32);
        match self.thumb(stem, pw, ph) {
            Some(img) => {
                ui.c.blit(img.data(), img.width(), img.height(), q.x, q.y);
                ui.c.corners(q, rad, bg);
            }
            None => scene(ui.c, q, rad),
        }
    }

    /// Boutons d'action d'une carte, posés dans `area` (en bas) : une ligne si elle tient, sinon deux.
    /// Les icônes tombent quand le libellé seul tient juste. Renvoie l'action choisie et le haut des boutons.
    fn v2_card_acts(&mut self, ui: &mut Ui, area: R, key: &str, small: bool) -> (Option<usize>, f32) {
        let style = |i: usize, sm: bool| {
            let b = if i == 0 { Btn::P } else { Btn::N };
            if sm { b.sm() } else { b }
        };
        let one = |sm: bool| (0..4).map(|i| Ui::btn_w(ACTS[i].0, true, style(i, sm)) + 4.0).sum::<f32>() + 3.0 * if sm { 6.0 } else { 8.0 };
        // Grande carte : boutons normaux si la ligne tient, sinon petits.
        let small = small || one(false) > area.w;
        let st = |i: usize| style(i, small);
        let bh = if small { 28.0 } else { 34.0 };
        let gap = if small { 6.0 } else { 8.0 };
        let mut act = None;
        if one(small) <= area.w {
            let y = area.bottom() - bh;
            let mut bx = area.x;
            for (i, (label, icon)) in ACTS.iter().enumerate() {
                let bw = Ui::btn_w(label, true, st(i)) + 4.0;
                if ui.btn(idn(key, i), r(bx, y, bw, bh), label, Some(icon), st(i)) {
                    act = Some(i);
                }
                bx += bw + gap;
            }
            return (act, y);
        }
        // Deux lignes de deux, boutons de même largeur.
        let bw = ((area.w - gap) / 2.0).floor();
        let top = area.bottom() - 2.0 * bh - gap;
        for (i, (label, icon)) in ACTS.iter().enumerate() {
            let q = r(area.x + (i % 2) as f32 * (bw + gap), top + (i / 2) as f32 * (bh + gap), bw, bh);
            let icon = (Ui::btn_w(label, true, st(i)) <= bw).then_some(*icon);
            if ui.btn(idn(key, i), q, label, icon, st(i)) {
                act = Some(i);
            }
        }
        (act, top)
    }

    /// Action d'une carte sur le clip `p`.
    fn v2_card_do(&mut self, act: usize, p: std::path::PathBuf, pick: &mut Option<std::path::PathBuf>) {
        match act {
            0 => *pick = Some(p),
            1 => self.send(Cmd::Video(VideoAct::Discord(10_000_000), p)),
            2 => self.send(Cmd::Video(VideoAct::Vertical(true), p)),
            _ => {
                // Ce clip seul (pas une sélection de Mes vidéos), puis confirmation selon les réglages : elle
                // s'affiche dans la grande carte, sur l'image du clip.
                (self.v_sel, self.home_play) = (Some(p), false);
                self.v_multi.clear();
                self.ask_delete();
            }
        }
    }

    /// Durée en pastille, en haut à droite d'une carte.
    fn v2_dur_tag(&self, ui: &mut Ui, q: R, secs: f64, inset: f32) {
        let d = dur(secs);
        let dw = text_w(&d, F::m(11.0, 600)) + 14.0;
        let dq = r(q.right() - inset - dw, q.y + inset, dw, 20.0);
        ui.c.rrect(dq, 10.0, Col(10, 9, 18, 200));
        ui.c.text_in(dq, 0, &d, F::m(11.0, 600), pal::TEXT);
    }

    /// Bandeau compact au-dessus de la grille : raccourcis à gauche, place libre et liens à droite.
    fn v2_home_strip(&mut self, ui: &mut Ui, q: R) {
        ui.c.rrect(q, 10.0, pal::PANEL);
        ui.c.border(q, 10.0, 1.0, pal::LINE);
        // À droite : tout voir, ouvrir le dossier.
        let mut ax = q.right() - 14.0;
        for (i, label) in ["Tout voir", "Ouvrir le dossier"].into_iter().enumerate() {
            let aw = text_w(label, F::s(12.5, 600));
            ax -= aw;
            let aq = r(ax, q.y, aw, q.h);
            let hot = ui.hot(aq);
            if ui.click(idn("home-a", i), aq) {
                if i == 0 {
                    self.select_tab(Tab::Videos);
                } else {
                    let p = self.cfg.out_dir.clone();
                    self.send(Cmd::Video(VideoAct::OpenFolder, p));
                }
            }
            ui.c.text(aq.x, aq.y, aq.h, label, F::s(12.5, 600), if hot { pal::TEXT } else if i == 0 { pal::SIGNAL } else { pal::TEXT3 });
            ax -= 16.0;
        }
        let mut limit = ax;
        if let Some(free) = self.free.get(&self.cfg.out_dir).copied() {
            let t = format!("{} libres", bytes(free));
            let tw = text_w(&t, F::s(12.0, 400));
            if limit - tw - 16.0 > q.x + 300.0 {
                limit -= tw;
                ui.c.text(limit, q.y, q.h, &t, F::s(12.0, 400), pal::OFF);
                limit -= 16.0;
            }
        }
        // À gauche : les raccourcis, tant qu'ils tiennent.
        let mut x = q.x + 14.0;
        x += ui.sc(x, q.y, q.h, "Raccourcis", pal::TEXT3, 600) + 14.0;
        let rows: [(&str, Option<String>); 5] =
            [("Clip", self.hk[0].clone()), ("REC", self.hk[1].clone()), ("Marque-page", self.hk[5].clone()), ("Barre", self.hk[2].clone()), ("FPS", self.hk[3].clone())];
        let f = F::s(12.5, 500);
        for (name, k) in rows.iter() {
            let Some(k) = k else { continue };
            let iw = text_w(name, f) + 7.0 + caps_w(k);
            if x + iw > limit {
                break;
            }
            x += ui.c.text(x, q.y, q.h, name, f, pal::TEXT2) + 7.0;
            keycaps(ui, x + caps_w(k), q.cy(), k);
            x += caps_w(k) + 18.0;
        }
    }

    pub fn v2_tab_home(&mut self, ui: &mut Ui, body: R) {
        if self.vids.is_none() && !self.home_asked {
            self.home_asked = true;
            self.send(Cmd::Videos);
        }
        let (x, w) = (body.x + 20.0, body.w - 40.0);
        let mut y = body.y + 14.0;
        let was_del = self.del_box;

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
            y += 38.0 + 10.0;
        }

        // Bandeau des raccourcis, au-dessus de la grille.
        self.v2_home_strip(ui, r(x, y, w, 36.0));
        y += 36.0 + 12.0;

        let list: Vec<Item> = self.vids.as_ref().map_or(vec![], |l| l.iter().map(|v| (v.path.clone(), v.stem.clone(), v.name.clone(), v.rec, v.secs, v.date, v.bytes)).collect());
        let key = self.hk[0].clone().unwrap_or_else(|| "Alt+X".into());

        // ---------- la grille ----------
        let view = r(body.x, y, body.w, body.bottom() - y);
        let clip = ui.scroll_begin(id("home-grid"), view);
        let gap = 14.0;
        let gw = w - 10.0; // place pour la barre de défilement
        let cols = (((gw + gap) / (210.0 + gap)).floor() as usize).clamp(3, 6);
        let cw = ((gw - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        let ch = (cw * 9.0 / 16.0).round();
        let hero = r(x, y, 2.0 * cw + gap, 2.0 * ch + gap);
        let mut pick = None;

        // Clip lu jusqu'au bout : retour à l'aperçu de base (avant : la dernière image restait figée).
        let t = &self.player.t;
        if self.home_play && !t.playing && t.dur > 0.0 && self.player.pos() >= t.dur - 0.1 {
            self.home_play = false;
        }
        // Un clip choisi ici se lit dans la grande carte, sans quitter l'accueil.
        let playing = if self.home_play { self.v_sel.clone().filter(|p| list.iter().any(|v| &v.0 == p)) } else { None };
        let deleting = if self.del_box { list.iter().find(|v| self.v_sel.as_ref() == Some(&v.0)).cloned() } else { None };

        // Cases 1×1 : à droite de la grande carte sur ses deux rangées, puis des rangées pleines.
        let cell = |n: usize| -> R {
            let side = cols - 2;
            let (row, col) = if n < 2 * side { (n / side, 2 + n % side) } else { (2 + (n - 2 * side) / cols, (n - 2 * side) % cols) };
            r(x + col as f32 * (cw + gap), y + row as f32 * (ch + gap), cw, ch)
        };

        match list.first() {
            _ if playing.is_some() => {
                self.player_view(ui, hero, 16.0);
                let xq = r(hero.right() - 12.0 - 32.0, hero.y + 12.0, 32.0, 32.0);
                ui.c.rrect(xq, 16.0, Col(10, 9, 18, 200));
                if ui.wbtn(id("home-stop"), xq, "x", false) {
                    self.player.pause();
                    self.home_play = false;
                }
            }
            // Suppression demandée ici : la même confirmation que dans Mes vidéos, sur l'image du clip.
            Some(_) if deleting.is_some() => {
                let (_, stem, ..) = deleting.clone().unwrap();
                self.v2_tile(ui, hero, &stem, 16.0, pal::BODY);
                scrim(ui, hero, 0.2, 16.0);
                let dw = (hero.w - 40.0).min(440.0);
                self.del_confirm(ui, hero.x + 20.0, hero.bottom() - 20.0 - 150.0, dw, 1);
            }
            Some((path, stem, name, rec, secs, date, size)) => {
                let hot = ui.hot(hero);
                self.v2_tile(ui, hero, stem, 16.0, pal::BODY);
                scrim(ui, hero, 0.35, 16.0);
                ui.c.border(hero, 16.0, 1.0, if hot { pal::LINE2 } else { pal::LINE });
                let bw = self.badge(ui, hero.x + 14.0, hero.y + 14.0, *rec);
                self.game_tag(ui, hero.x + 18.0 + bw, hero.y + 14.0, path);
                self.v2_dur_tag(ui, hero, *secs, 14.0);
                let area = r(hero.x + 18.0, hero.y, hero.w - 36.0, hero.h - 18.0);
                let (act, by) = self.v2_card_acts(ui, area, "hero", false);
                let title = crate::library::clip_title(name.rsplit_once('.').map_or(name.as_str(), |(a, _)| a));
                ui.c.text_cut(hero.x + 18.0, by - 64.0, 30.0, hero.w - 36.0, title, F::s(21.0, 750).ls(-0.02), pal::WHITE);
                let meta = format!("Dernier clip · {} · {}", when(*date), bytes(*size));
                ui.c.text_cut(hero.x + 18.0, by - 32.0, 18.0, hero.w - 36.0, &meta, F::s(12.5, 400), pal::TEXT2);
                let p = path.clone();
                match act {
                    Some(a) => self.v2_card_do(a, p, &mut pick),
                    None => {
                        if ui.click(id("hero-img"), r(hero.x, hero.y, hero.w, by - 70.0 - hero.y)) {
                            pick = Some(p);
                        }
                    }
                }
            }
            None => {
                let q = r(x, y, gw, hero.h);
                ui.c.rrect(q, 16.0, pal::PANEL);
                ui.c.border(q, 16.0, 1.0, pal::LINE);
                let t = if self.vids.is_none() {
                    "Chargement des vidéos…".to_string()
                } else if self.cfg.clipping {
                    format!("Aucun clip pour l'instant. En jeu, appuie sur **{key}** : {} deviennent une vidéo, ici.", last_words(self.cfg.buffer_secs))
                } else {
                    "Clipper est en pause : rien n'est enregistré. Le bouton **Activer**, en haut, relance l'enregistrement en continu.".to_string()
                };
                let sp = md(&t, F::s(14.0, 400), pal::TEXT3, 600, pal::TEXT);
                let tw = (q.w - 80.0).min(560.0);
                let th = ui.c.para(0.0, 0.0, tw, 22.0, &sp, false);
                ui.c.para(q.x + (q.w - tw) / 2.0, q.y + (q.h - th) / 2.0, tw, 22.0, &sp, true);
            }
        }

        // ---------- les autres clips, en 1×1 ----------
        let vis = ui.c.clip_rect();
        let n_small = list.len().saturating_sub(1);
        for (i, (path, stem, _, rec, secs, date, _)) in list.iter().skip(1).enumerate() {
            let q = cell(i);
            if q.bottom() < vis.y || q.y > vis.bottom() {
                continue; // hors de la vue : ni dessin ni miniature décodée
            }
            let hot = ui.hot(q);
            if deleting.as_ref().is_some_and(|d| &d.0 == path) {
                // Clip en cours de suppression : son image est dans la grande carte (pas décodée deux fois).
                scene(ui.c, q, 12.0);
                ui.c.rrect(q, 12.0, Col(10, 9, 18, 170));
                ui.c.border(q, 12.0, 1.0, pal::LINE);
                ui.c.text_in(q, 0, "Suppression demandée", F::s(12.5, 600), pal::TEXT2);
                continue;
            }
            self.v2_tile(ui, q, stem, 12.0, pal::BODY);
            if hot {
                // Survol : les actions de la carte, sur un voile sombre.
                ui.c.rrect(q, 12.0, Col(10, 9, 18, 170));
                ui.c.border(q, 12.0, 1.0, pal::TEXT3);
                let area = r(q.x + 8.0, q.y, q.w - 16.0, q.h - 8.0);
                let (act, top) = self.v2_card_acts(ui, area, &format!("card{i}"), true);
                let bw = self.badge(ui, q.x + 8.0, q.y + 8.0, *rec);
                self.game_tag(ui, q.x + 12.0 + bw, q.y + 8.0, path);
                self.v2_dur_tag(ui, q, *secs, 8.0);
                if let Some(a) = act {
                    self.v2_card_do(a, path.clone(), &mut pick);
                } else if ui.click(idn("home-v", i), r(q.x, q.y, q.w, top - 4.0 - q.y)) {
                    pick = Some(path.clone());
                }
            } else {
                scrim(ui, q, 0.5, 12.0);
                ui.c.border(q, 12.0, 1.0, pal::LINE);
                let bw = self.badge(ui, q.x + 8.0, q.y + 8.0, *rec);
                self.game_tag(ui, q.x + 12.0 + bw, q.y + 8.0, path);
                self.v2_dur_tag(ui, q, *secs, 8.0);
                ui.c.text_cut(q.x + 10.0, q.bottom() - 28.0, 20.0, q.w - 20.0, &when(*date), F::s(12.5, 650), pal::WHITE);
                // Clic sans survol (tests, écran tactile) : lu dans la grande carte.
                if ui.click(idn("home-v", i), q) {
                    pick = Some(path.clone());
                }
            }
        }

        // Dernière case : toutes les vidéos.
        let mut content = if list.is_empty() { hero.bottom() } else { hero.bottom().max(if n_small > 0 { cell(n_small - 1).bottom() } else { 0.0 }) };
        if !list.is_empty() {
            let q = cell(n_small);
            let hot = ui.hot(q);
            ui.c.rrect(q, 12.0, if hot { pal::RAISE } else { pal::PANEL });
            ui.c.border(q, 12.0, 1.0, if hot { pal::LINE2 } else { pal::LINE });
            let t = format!("{} vidéo{}", list.len(), if list.len() > 1 { "s" } else { "" });
            ui.c.icon("video", q.cx() - 11.0, q.cy() - 34.0, 22.0, if hot { pal::SIGNAL } else { pal::TEXT3 });
            ui.c.text_in(r(q.x, q.cy() - 6.0, q.w, 20.0), 0, "Toutes les vidéos", F::s(13.5, 650), pal::TEXT);
            ui.c.text_in(r(q.x, q.cy() + 14.0, q.w, 18.0), 0, &t, F::s(12.0, 400), pal::TEXT3);
            if ui.click(id("home-all"), q) {
                self.select_tab(Tab::Videos);
            }
            content = content.max(q.bottom());
        }
        ui.scroll_end(id("home-grid"), view, content + 16.0 - view.y, clip);
        // Lecture ou suppression demandée depuis une carte : elle s'affiche dans la grande carte, en haut de la
        // grille. La grille y remonte, sinon le lecteur ou la confirmation resteraient hors de vue.
        if pick.is_some() || (self.del_box && !was_del) {
            ui.s.scroll.insert(id("home-grid"), 0.0);
            ui.s.scroll_to.insert(id("home-grid"), 0.0);
        }

        if let Some(p) = pick {
            // Lu dans la grande carte de l'accueil (le même clip reste choisi dans Mes vidéos).
            self.home_play = true;
            self.pick(Some(p));
            if let Some((p, secs, audio, true)) = self.cur().map(|v| (v.path.clone(), v.secs, v.audio, v.video)) {
                self.player.open_playing(&p, secs, audio);
            }
        }
    }
}

impl Front {
    /// Apparence « Onglets » : onglets segmentés dans la barre du haut, corps dessous jusqu'en bas.
    pub fn v2_layout(&mut self, ui: &mut Ui, w: f32, h: f32) {
        ui.s.foot = 0.0;
        let nav = self.v2_top_bar(ui, w);
        self.drag_zone(ui, TOP_H, &[nav]);
        let body = self.v2_group_pills(ui, r(1.0, TOP_H, w - 2.0, h - TOP_H - 1.0));
        if self.tab == Tab::Home {
            self.v2_tab_home(ui, body);
        } else {
            self.tab_body(ui, body);
        }
    }
}