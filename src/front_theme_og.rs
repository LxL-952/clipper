//! Barre latérale (navigation) et onglet « Accueil » : ce que fait Clipper, ses raccourcis, les derniers clips.
use crate::cmd::{Cmd, VideoAct};
use crate::front::{Front, Tab, bytes, dur, when};
use crate::front_b::dur_words;

/// « Les 3 dernières minutes sont », « La dernière minute est », « Les 45 dernières secondes sont » ;
/// sans verbe et en minuscule si `verb` est faux.
fn last_words(s: u32, verb: bool) -> String {
    let (txt, plural) = match s {
        60 => ("la dernière minute".to_string(), false),
        s if s % 60 == 0 => (format!("les {} dernières minutes", s / 60), true),
        s if s < 60 => (format!("les {s} dernières secondes"), true),
        s => (format!("les dernières {}", dur_words(s)), true),
    };
    if !verb {
        return txt;
    }
    let mut c = txt.chars();
    let cap = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
    format!("{cap} {}", if plural { "sont" } else { "est" })
}
use crate::gfx::{F, R, hex, md, pal, r, scene, text_w};
use crate::widgets::{Btn, Ui, id, idn};

/// Largeur de la barre latérale. La fenêtre a grandi d'autant : les onglets gardent leur largeur d'avant.
pub const RAIL_W: f32 = 208.0;

/// Entrées de la barre : onglet, libellé, icône, sous-entrées (affichées quand l'entrée est ouverte).
const NAV: [(Tab, &str, &str, &[(Tab, &str)]); 6] = [
    (Tab::Home, "Accueil", "home", &[]),
    (Tab::Videos, "Mes vidéos", "video", &[]),
    (Tab::Clip, "Réglages", "sliders", &[(Tab::Clip, "Capture"), (Tab::Audio, "Son"), (Tab::Advanced, "Avancé")]),
    (Tab::Stats, "Performances", "perf", &[]),
    (Tab::Tools, "Outils", "tools", &[(Tab::Tools, "Nettoyage"), (Tab::Drivers, "Pilotes")]),
    (Tab::Look, "Apparence", "palette", &[]),
];

/// Encodeur en un mot, pour l'encadré d'état.
fn chip_word(enc: &str) -> &'static str {
    if enc.contains("nvenc") {
        "NVIDIA"
    } else if enc.contains("amf") {
        "AMD"
    } else if enc.contains("qsv") {
        "Intel"
    } else {
        "Processeur"
    }
}

impl Front {
    pub fn og_rail(&mut self, ui: &mut Ui, q: R) {
        ui.c.rect(q, pal::GROUND);
        ui.c.rect(r(q.right() - 1.0, q.y, 1.0, q.h), pal::LINE);
        let (x, w) = (q.x + 10.0, q.w - 21.0);
        let mut y = q.y + 12.0;
        let mut pick = None;
        let drv_update = self.drv.status == "update";
        for (i, (tab, label, icon, subs)) in NAV.iter().enumerate() {
            let open = *tab == self.tab || subs.iter().any(|(t, _)| *t == self.tab);
            let cell = r(x, y, w, 36.0);
            let hot = ui.hot(cell);
            if ui.click(idn("nav", i), cell) {
                pick = Some(*tab);
            }
            // Entrée ouverte : fond relevé ; ses sous-entrées portent la sélection exacte.
            if open {
                ui.c.rrect(cell, 8.0, pal::RAISE);
            } else if hot {
                ui.c.rrect(cell, 8.0, pal::PANEL);
            }
            let fg = if open { pal::TEXT } else if hot { pal::TEXT2 } else { pal::TEXT3 };
            ui.c.icon(icon, cell.x + 11.0, cell.y + 10.0, 16.0, if open { pal::SIGNAL } else { fg });
            ui.c.text(cell.x + 38.0, cell.y, cell.h, label, F::s(13.5, if open { 600 } else { 500 }), fg);
            if *tab == Tab::Videos {
                if let Some(n) = self.vids.as_ref().map(Vec::len).filter(|n| *n > 0) {
                    ui.c.text_in(r(cell.x, cell.y, cell.w - 10.0, cell.h), 1, &n.to_string(), F::m(11.5, 400), pal::OFF);
                }
            }
            if *tab == Tab::Tools && drv_update {
                ui.led(cell.right() - 14.0, cell.cy(), 7.0, pal::WARN);
            }
            y += 38.0;
            if open && !subs.is_empty() {
                for (j, (st, sl)) in subs.iter().enumerate() {
                    let sc = r(x + 26.0, y, w - 26.0, 30.0);
                    let on = *st == self.tab;
                    let hot = ui.hot(sc);
                    if ui.click(idn("navsub", i * 10 + j), sc) {
                        pick = Some(*st);
                    }
                    if on {
                        ui.c.rrect(sc, 6.0, pal::PANEL);
                    }
                    let col = if on { pal::TEXT } else if hot { pal::TEXT2 } else { pal::TEXT3 };
                    let tx = sc.x + 10.0 + ui.c.text(sc.x + 10.0, sc.y, sc.h, sl, F::s(12.5, if on { 600 } else { 500 }), col);
                    if *st == Tab::Drivers && drv_update {
                        ui.c.text(tx + 8.0, sc.y, sc.h, &self.drv.latest.clone(), F::m(11.0, 400), pal::WARN);
                    }
                    y += 31.0;
                }
                y += 4.0;
            }
        }
        if let Some(t) = pick {
            self.select_tab(t);
        }

        // Dernier jeu clippé, avec l'icône de son exe (le vrai logo du jeu).
        let ip = (28.0 * ui.c.s).round() as u32;
        if self.game.as_ref().is_none_or(|(p, _)| *p != ip) {
            self.game = Some((ip, crate::gameicon::load(ip, pal::GROUND)));
        }
        if let Some((_, Some((name, icon)))) = &self.game {
            y += 6.0;
            ui.c.rect(r(x + 4.0, y, w - 8.0, 1.0), pal::LINE);
            y += 12.0;
            let gq = r(x + 6.0, y, 28.0, 28.0);
            match icon {
                Some(img) => {
                    ui.c.blit(img.data(), img.width(), img.height(), gq.x, gq.y);
                    ui.c.corners(gq, 6.0, pal::GROUND);
                }
                None => {
                    ui.c.rrect(gq, 6.0, pal::RAISE);
                    let first: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
                    ui.c.text_in(gq, 0, &first, F::s(13.0, 700), pal::TEXT2);
                }
            }
            ui.c.text_cut(gq.right() + 10.0, y - 2.0, 18.0, w - 50.0, name, F::s(13.0, 600), pal::TEXT);
            ui.c.text(gq.right() + 10.0, y + 15.0, 15.0, "dernier jeu clippé", F::s(11.5, 400), pal::OFF);
        }

        // Encadré d'état, en bas : capture en marche ou non, qualité, puce d'encodage, place sur le disque.
        let rows: Vec<(&str, String)> = {
            let mut v = vec![
                ("Qualité", format!("{}p · {}", self.cfg.clip.height, self.cfg.clip.fps)),
                ("Encodeur", chip_word(&self.cfg.encoder).to_string()),
            ];
            if let Some(free) = self.free.get(&self.cfg.out_dir) {
                let drive = self.cfg.out_dir.components().next().map(|c| c.as_os_str().to_string_lossy().trim_end_matches('\\').to_string()).unwrap_or_default();
                v.push((if drive.len() <= 3 && !drive.is_empty() { "Disque" } else { "Libre" }, format!("{} {}", drive, bytes(*free)).trim().to_string()));
            }
            v
        };
        let bh = 12.0 + 20.0 + rows.len() as f32 * 21.0 + 8.0;
        let b = r(x, q.bottom() - 12.0 - bh, w, bh);
        ui.c.rrect(b, 10.0, pal::BODY);
        ui.c.border(b, 10.0, 1.0, pal::LINE);
        let (led, state) = if self.recording {
            (pal::REC, "REC en cours")
        } else if self.cfg.clipping {
            (pal::OK, "Prêt à clipper")
        } else {
            (pal::OFF, "Clipping en pause")
        };
        ui.led(b.x + 16.0, b.y + 22.0, 8.0, led);
        ui.c.text(b.x + 27.0, b.y + 12.0, 20.0, state, F::s(12.5, 600), if self.cfg.clipping || self.recording { led } else { pal::TEXT3 });
        let mut ry = b.y + 36.0;
        for (k, v) in rows {
            ui.c.text(b.x + 12.0, ry, 21.0, k, F::s(12.0, 400), pal::OFF);
            ui.c.text_in(r(b.x, ry, b.w - 12.0, 21.0), 1, &v, F::s(12.0, 500), pal::TEXT2);
            ry += 21.0;
        }
    }

    pub fn og_tab_home(&mut self, ui: &mut Ui, body: R) {
        if self.vids.is_none() && !self.home_asked {
            self.home_asked = true;
            self.send(Cmd::Videos);
        }
        let (x, w) = (body.x + 24.0, body.w - 48.0);
        let mut y = body.y + 18.0;

        // Pas en administrateur : une ligne, qui ne cache rien. La croix la masque jusqu'au prochain lancement.
        if !self.elevated && !self.admin_note_closed {
            let on = self.cfg.admin_mode;
            let label = if on { "Relancer en administrateur" } else { "Activer" };
            let q = r(x, y, w, 38.0);
            ui.c.rrect(q, 8.0, pal::WARN.a(0.07));
            ui.c.border(q, 8.0, 1.0, pal::WARN.a(0.28));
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
                // Une seule autorisation Windows, puis relance en administrateur (voir « Avancé »).
                self.admin_busy = true;
                self.send(Cmd::AdminMode(true));
            }
            y += 38.0 + 14.0;
        }

        // ---------- état : ce qui se passe en ce moment, et les deux actions ----------
        let key = self.hk[0].clone().unwrap_or_else(|| "Alt+X".into());
        let hero = r(x, y, w, 88.0);
        ui.c.rrect(hero, 12.0, pal::PANEL);
        ui.c.border(hero, 12.0, 1.0, pal::LINE);
        let (led, title, sub) = if self.recording {
            let s = self.rec_t0.elapsed().as_secs();
            (pal::REC, format!("REC en cours · {:02}:{:02}", s / 60, s % 60), format!("Rappuie sur **{}** pour l'arrêter : la vidéo complète sera enregistrée.", self.hk[1].clone().unwrap_or_default()))
        } else if self.cfg.clipping {
            (pal::OK, format!("Clipper enregistre en continu"), format!("{} sont prêtes. Une belle action ? Appuie sur **{key}** : elles deviennent une vidéo, sans couper ta partie.", last_words(self.cfg.buffer_secs, false).replacen('l', "L", 1)))
        } else {
            (pal::OFF, "Clipper est en pause".to_string(), format!("Rien n'est enregistré : **{key}** ne fait rien tant que l'enregistrement en continu est coupé."))
        };
        // Pastille d'état avec un halo fixe (pas d'animation : la fenêtre ne se redessine pas pour rien).
        ui.c.circle(hero.x + 26.0, hero.y + 30.0, 11.0, led.a(0.16));
        ui.led(hero.x + 26.0, hero.y + 30.0, 10.0, led);
        if self.recording {
            self.wake_in(std::time::Duration::from_secs(1)); // compteur du REC
        }
        ui.c.text(hero.x + 46.0, hero.y + 18.0, 24.0, &title, F::s(17.0, 650).ls(-0.01), pal::TEXT);
        let sp = md(&sub, F::s(12.5, 400), pal::TEXT3, 600, pal::TEXT);
        // Boutons à droite : Clip (principal) et REC.
        let rec_label = if self.recording { "Arrêter le REC" } else { "REC" };
        let rw = Ui::btn_w(rec_label, false, Btn::N) + 6.0;
        let (label, icon) = if self.cfg.clipping { ("Clipper maintenant", "b-clip") } else { ("Activer", "check") };
        let cw = Ui::btn_w(label, true, Btn::P) + 8.0;
        let by = hero.y + (hero.h - 36.0) / 2.0;
        ui.c.para(hero.x + 46.0, hero.y + 44.0, hero.w - 46.0 - cw - rw - 44.0, 18.0, &sp, true);
        if ui.btn(id("home-clip"), r(hero.right() - 16.0 - cw, by, cw, 36.0), label, Some(icon), Btn::P) {
            if self.cfg.clipping {
                self.send(Cmd::Clip);
            } else {
                self.set("clipping", serde_json::json!(true));
            }
        }
        if self.cfg.clipping && ui.btn(id("home-rec"), r(hero.right() - 16.0 - cw - 8.0 - rw, by, rw, 36.0), rec_label, None, if self.recording { Btn::D } else { Btn::N }) {
            self.send(Cmd::Rec);
        }
        y += hero.h + 18.0;

        // ---------- ce que Clipper sait faire : chaque fonction avec son raccourci ou son accès ----------
        ui.c.text(x, y, 20.0, "Ce que tu peux faire", F::s(13.5, 600), pal::TEXT2);
        y += 28.0;
        let drv_new = (self.drv.status == "update").then(|| self.drv.latest.clone());
        let feats: [(&'static str, &str, String, Option<String>, Option<Tab>); 6] = [
            ("b-clip", "Clip instantané", format!("Garde {}", last_words(self.cfg.buffer_secs, false)), self.hk[0].clone(), None),
            ("b-buf", "REC", "Enregistre toute une partie, sans limite".into(), self.hk[1].clone(), None),
            ("b-fps", "Compteur FPS", "FPS et charge CPU / GPU en jeu".into(), self.hk[3].clone(), Some(Tab::Stats)),
            ("b-set", "Barre en jeu", "Clips et réglages, sans quitter le jeu".into(), self.hk[2].clone(), None),
            ("dl", "Pour Discord", "Un clip de moins de 10 Mo, prêt à coller".into(), None, Some(Tab::Videos)),
            ("chip", "Nettoyage et pilotes", drv_new.as_ref().map_or("Libère la RAM, garde ton pilote à jour".into(), |v| format!("Pilote {v} disponible")), None, Some(Tab::Tools)),
        ];
        let gap = 10.0;
        let fw = ((w - 2.0 * gap) / 3.0).floor();
        let fh = 66.0;
        let mut go = None;
        for (i, (icon, name, hint, key, tab)) in feats.iter().enumerate() {
            let q = r(x + (i % 3) as f32 * (fw + gap), y + (i / 3) as f32 * (fh + gap), fw, fh);
            let hot = tab.is_some() && ui.hot(q);
            ui.c.rrect(q, 10.0, if hot { pal::RAISE } else { pal::PANEL });
            ui.c.border(q, 10.0, 1.0, if hot { pal::LINE2 } else { pal::LINE });
            // Pastille d'icône : orange pour les deux gestes principaux (clip, REC).
            let ic = r(q.x + 12.0, q.y + 13.0, 30.0, 30.0);
            ui.c.rrect(ic, 8.0, if i < 2 { pal::SIGNAL_SOFT } else { pal::RAISE });
            ui.c.icon(icon, ic.x + 7.0, ic.y + 7.0, 16.0, if i < 2 { pal::SIGNAL } else { pal::TEXT2 });
            let tx = ic.right() + 11.0;
            // À droite : le raccourci en touches, ou une flèche vers l'onglet.
            let mut right = q.right() - 12.0;
            match (key, tab) {
                (Some(k), _) => {
                    let parts: Vec<&str> = k.split('+').collect();
                    let widths: Vec<f32> = parts.iter().map(|p| text_w(p, F::m(11.5, 600)) + 10.0).collect();
                    let total = widths.iter().sum::<f32>() + 3.0 * (parts.len() as f32 - 1.0);
                    let mut kx = right - total;
                    right = kx - 8.0;
                    for (part, pw) in parts.iter().zip(widths) {
                        let cap = r(kx, q.y + 13.0, pw, 20.0);
                        ui.c.rrect(r(cap.x, cap.y + 1.0, cap.w, cap.h), 4.0, pal::LINE2);
                        ui.c.rrect(cap, 4.0, pal::RAISE);
                        ui.c.border(cap, 4.0, 1.0, pal::LINE2);
                        ui.c.text_in(cap, 0, part, F::m(11.5, 600), pal::TEXT);
                        kx += pw + 3.0;
                    }
                }
                (None, Some(_)) => {
                    ui.c.icon("chev", q.right() - 26.0, q.y + 15.0, 14.0, if hot { pal::TEXT } else { pal::OFF });
                    right = q.right() - 32.0;
                }
                _ => {}
            }
            ui.c.text_cut(tx, q.y + 12.0, 20.0, right - tx, name, F::s(13.0, 600), pal::TEXT);
            let warn = i == 5 && drv_new.is_some();
            ui.c.text_cut(tx, q.y + 33.0, 18.0, q.right() - 12.0 - tx, hint, F::s(12.0, 400), if warn { pal::WARN } else { pal::TEXT3 });
            if let Some(t) = tab {
                if ui.click(idn("home-f", i), q) {
                    go = Some(*t);
                }
            }
        }
        if let Some(t) = go {
            self.select_tab(t);
        }
        y += 2.0 * fh + gap + 18.0;
        // ---------- derniers clips ----------
        let foot_h = 44.0;
        let list: Vec<(std::path::PathBuf, String, String, bool, f64, u64, u64)> =
            self.vids.as_ref().map_or(vec![], |l| l.iter().take(5).map(|v| (v.path.clone(), v.stem.clone(), v.name.clone(), v.rec, v.secs, v.date, v.bytes)).collect());
        let today = {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            self.vids.as_ref().map_or((0, 0), |l| l.iter().filter(|v| now.saturating_sub(v.date) < 12 * 3600).fold((0, 0), |(n, b), v| (n + 1, b + v.bytes)))
        };
        if body.bottom() - foot_h - 14.0 - y - 28.0 >= 92.0 {
            let mut hx = x + ui.c.text(x, y, 20.0, "Derniers clips", F::s(13.5, 600), pal::TEXT2);
            if today.0 > 0 {
                hx += 8.0;
                ui.c.text(hx, y, 20.0, &format!("· {} ces 12 dernières heures · {}", today.0, bytes(today.1)), F::s(12.0, 400), pal::OFF);
            }
            let all = "Toutes les vidéos";
            let aw = text_w(all, F::s(12.5, 600));
            let aq = r(x + w - aw, y, aw, 20.0);
            let ahot = ui.hot(aq);
            if ui.click(id("home-all"), aq) {
                self.select_tab(Tab::Videos);
            }
            ui.c.text(aq.x, aq.y, aq.h, all, F::s(12.5, 600), if ahot { hex(0xff9a5c) } else { pal::SIGNAL });
            y += 28.0;
            let gh = (body.bottom() - foot_h - 14.0 - y).max(90.0);
            if list.is_empty() {
                let q = r(x, y, w, gh.min(120.0));
                ui.c.rrect(q, 12.0, pal::PANEL);
                ui.c.border(q, 12.0, 1.0, pal::LINE);
                let t = if self.vids.is_none() { "Chargement des vidéos…".to_string() } else { format!("Aucun clip pour l'instant. En jeu, appuie sur **{key}** : le clip apparaîtra ici.") };
                let sp = md(&t, F::s(13.0, 400), pal::TEXT3, 600, pal::TEXT);
                let th = ui.c.para(0.0, 0.0, q.w - 48.0, 19.0, &sp, false);
                ui.c.para(q.x + 24.0, q.y + (q.h - th) / 2.0, q.w - 48.0, 19.0, &sp, true);
            } else {
                // Le plus récent en grand à gauche, les quatre suivants en deux rangées à droite.
                let gap = 12.0;
                let big_w = ((w - 2.0 * gap) * 0.44).round();
                let small_w = ((w - big_w - 2.0 * gap) / 2.0).floor();
                // Fenêtre basse : une seule rangée à droite (deux clips), sinon deux rangées (quatre clips).
                let rows = if gh >= 200.0 { 2 } else { 1 };
                let small_h = ((gh - gap * (rows as f32 - 1.0)) / rows as f32).floor();
                let mut pick = None;
                for (i, (path, stem, name, rec, secs, date, size)) in list.iter().take(1 + 2 * rows).enumerate() {
                    let q = if i == 0 {
                        r(x, y, big_w, gh)
                    } else {
                        let j = i - 1;
                        r(x + big_w + gap + (j % 2) as f32 * (small_w + gap), y + (j / 2) as f32 * (small_h + gap), small_w, small_h)
                    };
                    let hot = ui.hot(q);
                    let caption = if i == 0 { 44.0 } else { 24.0 };
                    let t = r(q.x, q.y, q.w, q.h - caption);
                    ui.c.rrect(q, 9.0, pal::PANEL);
                    let (pw, ph) = ((t.w * ui.c.s).round() as u32, (t.h * ui.c.s).round() as u32);
                    let drawn = match self.thumb(stem, pw, ph) {
                        Some(img) => {
                            ui.c.blit(img.data(), img.width(), img.height(), t.x, t.y);
                            ui.c.corners(t, 9.0, pal::BODY);
                            true
                        }
                        None => false,
                    };
                    if !drawn {
                        scene(ui.c, t, 9.0);
                    }
                    ui.c.rect(r(t.x, t.bottom() - 1.0, t.w, 1.0), pal::LINE);
                    ui.c.border(q, 9.0, 1.0, if hot { pal::TEXT3 } else { pal::LINE });
                    self.badge(ui, t.x + 7.0, t.y + 7.0, *rec);
                    let d = dur(*secs);
                    let dw = text_w(&d, F::m(11.0, 400)) + 10.0;
                    ui.c.rrect(r(t.right() - 7.0 - dw, t.bottom() - 7.0 - 20.0, dw, 20.0), 3.0, hex(0x080a08).a(0.82));
                    ui.c.text(t.right() - 2.0 - dw, t.bottom() - 27.0, 20.0, &d, F::m(11.0, 400), pal::TEXT);
                    if i == 0 {
                        ui.c.circle(t.cx(), t.cy(), 20.0, hex(0x050705).a(if hot { 0.82 } else { 0.65 }));
                        ui.c.icon("play", t.cx() - 8.0, t.cy() - 9.0, 18.0, pal::TEXT);
                        ui.c.text_cut(q.x + 10.0, t.bottom() + 5.0, 18.0, q.w - 20.0, name, F::s(13.0, 600), pal::TEXT);
                        ui.c.text_cut(q.x + 10.0, t.bottom() + 23.0, 16.0, q.w - 20.0, &format!("{} · {}", when(*date), bytes(*size)), F::s(11.5, 400), pal::OFF);
                    } else {
                        ui.c.text_cut(q.x + 9.0, t.bottom() + 3.0, 18.0, q.w - 18.0, &format!("{} · {}", when(*date), bytes(*size)), F::s(11.5, 400), pal::TEXT3);
                    }
                    if ui.click(idn("home-v", i), q) {
                        pick = Some(path.clone());
                    }
                }
                if let Some(p) = pick {
                    self.select_tab(Tab::Videos);
                    self.pick(Some(p));
                }
            }
        }

        // ---------- où vont les vidéos ----------
        let fy = body.bottom() - foot_h;
        ui.c.rect(r(x, fy, w, 1.0), pal::LINE);
        ui.c.icon("folder", x, fy + 14.0, 16.0, pal::OFF);
        let lx = x + 24.0 + ui.c.text(x + 24.0, fy + 6.0, 32.0, "Enregistrés dans", F::s(12.5, 400), pal::OFF) + 7.0;
        let dir = self.cfg.out_dir.display().to_string();
        let ow = Ui::btn_w("Ouvrir", false, Btn::N);
        ui.c.text_cut(lx, fy + 6.0, 32.0, x + w - ow - 16.0 - lx, &dir, F::m(12.0, 400), pal::TEXT2);
        if ui.btn(id("home-open"), r(x + w - ow, fy + 9.0, ow, 28.0), "Ouvrir", None, Btn::N) {
            let p = self.cfg.out_dir.clone();
            self.send(Cmd::Video(VideoAct::OpenFolder, p));
        }
    }
}

impl Front {
    /// Apparence OG (avant la DA violette du 6/12) : barre de titre de 51 px, rail à gauche, onglet à droite.
    /// Couleurs : gfx::OG_MAP.
    pub fn og_layout(&mut self, ui: &mut Ui, w: f32, h: f32) {
        ui.s.foot = 0.0;
        self.og_titlebar(ui, w);
        self.og_rail(ui, r(1.0, 51.0, RAIL_W, h - 52.0));
        let body = r(1.0 + RAIL_W, 51.0, w - 2.0 - RAIL_W, h - 52.0);
        if self.tab == Tab::Home {
            self.og_tab_home(ui, body);
        } else {
            self.tab_body(ui, body);
        }
    }

    fn og_titlebar(&mut self, ui: &mut Ui, w: f32) {
        let c = &mut *ui.c;
        c.rect(r(1.0, 50.0, w - 2.0, 1.0), pal::LINE);
        // Fond de la barre de titre au-dessus du rail, de la même couleur que lui.
        c.rect(r(1.0, 1.0, RAIL_W, 49.0), pal::GROUND);
        crate::gfx::logo(c, 17.0, 15.0, 20.0, 1.0, tiny_skia::Transform::identity());
        let x = 44.0 + c.text(44.0, 4.0, 44.0, "Clipper", F::s(14.5, 700).ls(-0.01), pal::TEXT) + 7.0;
        c.text(x, 5.0, 44.0, env!("CARGO_PKG_VERSION"), F::s(11.5, 500), pal::OFF);
        // Boutons de fenêtre, de droite à gauche.
        let mut rx = w - 1.0 - 6.0 - 36.0;
        let q = r(rx, 9.0, 36.0, 32.0);
        if ui.wbtn(id("wClose"), q, "x", true) && self.closing.is_none() {
            self.flush();
            self.player.pause();
            self.closing = Some(ui.now);
        }
        self.tooltip(ui, id("wClose"), q, "Fermer");
        rx -= 4.0 + 36.0;
        let q = r(rx, 9.0, 36.0, 32.0);
        if ui.wbtn(id("wMax"), q, if self.maximized { "restore" } else { "max" }, false) {
            self.toggle_max();
        }
        self.tooltip(ui, id("wMax"), q, if self.maximized { "Restaurer (F11)" } else { "Agrandir (F11)" });
        rx -= 4.0 + 36.0;
        let q = r(rx, 9.0, 36.0, 32.0);
        if ui.wbtn(id("wMin"), q, "min", false) {
            self.send(Cmd::Minimize);
        }
        self.tooltip(ui, id("wMin"), q, "Réduire");
        if self.recording {
            let secs = self.rec_t0.elapsed().as_secs();
            let t = format!("{:02}:{:02}", secs / 60, secs % 60);
            let tw = text_w("REC ", F::s(12.0, 400)) + text_w(&t, F::m(12.0, 400));
            rx -= 14.0 + tw + 14.0;
            let blink = (self.rec_t0.elapsed().as_millis() % 1600) < 800;
            ui.led(rx + 3.5, 26.0, 7.0, pal::REC.a(if blink { 1.0 } else { 0.35 }));
            let x2 = rx + 14.0 + ui.c.text(rx + 14.0, 4.0, 44.0, "REC ", F::s(12.0, 400), hex(0xffd9d5));
            ui.c.text(x2, 4.0, 44.0, &t, F::m(12.0, 400), hex(0xffd9d5));
        }
        self.drag_zone(ui, 50.0, &[]);
    }
}