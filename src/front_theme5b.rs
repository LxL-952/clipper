//! Apparence « Clips d'abord » : l'onglet Vidéos de la variante 5 (lecteur en grand, bande de temps,
//! liste des clips), seules les fonctions qu'elle change ; le reste vient de front_b.rs.
//! Vue « Clips » (liste par jour, lecteur, inspecteur), onglets « Pilotes » et « Outils », et l'habillage du
//! lecteur (commandes par-dessus l'image).
use crate::cmd::{Cmd, VideoAct};
use crate::front::{Front, bytes, dur, when};
use crate::gfx::{F, R, hex, md, pal, r, scene, text_w};
use crate::widgets::{Btn, Note, Ui, id, idn};
use serde_json::json;

const RATES: [f32; 5] = [1.0, 1.5, 2.0, 0.25, 0.5];

pub(crate) fn dur_words(s: u32) -> String {
    if s < 60 {
        format!("{s} secondes")
    } else if s % 60 != 0 {
        format!("{} min {} s", s / 60, s % 60)
    } else {
        format!("{} minute{}", s / 60, if s > 60 { "s" } else { "" })
    }
}

/// Jour local (année, mois, jour) et heure « 21:14 » d'une date Unix.
fn local(unix: u64) -> ((u16, u16, u16), String) {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let ticks = (unix + 11_644_473_600) * 10_000_000;
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut loc): (SYSTEMTIME, SYSTEMTIME) = unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
    unsafe {
        FileTimeToSystemTime(&ft, &mut utc);
        SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut loc);
    }
    ((loc.wYear, loc.wMonth, loc.wDay), format!("{:02}:{:02}", loc.wHour, loc.wMinute))
}

/// Intertitre de la liste des clips : « Aujourd'hui », « Hier », « 5 novembre », « 5 novembre 2025 ».
fn day_label(day: (u16, u16, u16), today: (u16, u16, u16), yday: (u16, u16, u16)) -> String {
    const M: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
    let m = M[(day.1 as usize).clamp(1, 12) - 1];
    if day == today {
        "Aujourd'hui".into()
    } else if day == yday {
        "Hier".into()
    } else if day.0 == today.0 {
        format!("{} {m}", day.2)
    } else {
        format!("{} {m} {}", day.2, day.0)
    }
}

/// Titre court d'un clip dans la liste : le jeu pour les noms donnés par Clipper ; « Clip » ou « REC » pour
/// les anciens noms datés (« Clip 2026-11-01 21-14-03 ») : le jour et l'heure sont déjà affichés à côté.
fn list_title(stem: &str) -> &str {
    let t = crate::library::clip_title(stem);
    if t != stem {
        return t;
    }
    let mut it = stem.rsplitn(3, ' ');
    let (time, date, head) = (it.next().unwrap_or(""), it.next().unwrap_or(""), it.next().unwrap_or(""));
    let b = |s: &str, i: usize| s.as_bytes().get(i) == Some(&b'-');
    if time.len() == 8 && b(time, 2) && b(time, 5) && date.len() == 10 && b(date, 4) && b(date, 7) && !head.is_empty() { head } else { stem }
}
impl Front {
    /// Lecteur : image, puis commandes aux couleurs de l'app (barre de position, lecture, vitesse, son, plein écran).
    pub fn v5_player_view(&mut self, ui: &mut Ui, q: R, rad: f32) {
        let now = ui.now;
        ui.c.rrect(q, rad, pal::BLACK);
        if rad > 0.0 {
            ui.c.outline(q, rad, 1.0, pal::LINE2);
        }
        self.player.set_size(q.w * ui.c.s, q.h * ui.c.s);
        let open = self.player.file.is_some();
        // En attendant la 1re image du clip : sa miniature (plus de cadre noir « Préparation… » qui
        // clignotait à chaque clic), puis fondu vers la vidéo.
        let fade = self.player.fade();
        let mut thumb = open && fade < 1.0 && self.player_thumb(ui, q);
        let has = open && self.player.draw(ui.c, q, fade);
        if open && !has {
            thumb = self.player_thumb(ui, q);
        }
        if (has || thumb) && rad > 0.0 {
            // Lecteur posé sur le fond de la vue Clips.
            ui.c.corners(q, rad, pal::BODY);
            ui.c.outline(q, rad, 1.0, pal::LINE2);
        }
        if !has && !thumb {
            let t = if open { "Préparation de la lecture…" } else if self.cur().is_some_and(|v| !v.video) { "Ce fichier ne contient aucune image." } else if self.cur().is_some() { "" } else if self.vids.as_ref().is_some_and(|v| !v.is_empty()) { "Choisissez un clip dans la liste à gauche." } else { "" };
            ui.c.text_in(q, 0, t, F::s(12.5, 400), pal::TEXT3);
        }
        if !open {
            return;
        }
        let inside = q.has(ui.mouse());
        if inside && (ui.i.mouse != self.p_mouse || ui.i.pressed) {
            self.p_idle = now;
            self.p_mouse = ui.i.mouse;
        }
        let playing = self.player.t.playing;
        let idle = playing && ui.s.active == 0 && (!inside || now.duration_since(self.p_idle).as_secs_f32() > 2.2);
        let a = ui.anim(id("p-idle"), if idle { 0.0 } else { 1.0 }, 0.25);
        if playing && !idle {
            self.wake_in(std::time::Duration::from_millis(300));
        }
        let cq = |lo: f32, pct: f32, hi: f32| (q.w * pct / 100.0).clamp(lo, hi);
        let (pt, px, pb) = (cq(12.0, 5.0, 22.0), cq(4.0, 1.6, 8.0), cq(2.0, 1.0, 6.0));
        let (bh, bw, ic, fs) = (cq(24.0, 6.6, 32.0), cq(24.0, 7.0, 34.0), cq(14.0, 3.8, 18.0), cq(10.0, 2.5, 12.5));
        let pc = r(q.x, q.bottom() - (pt + 18.0 + bh + pb), q.w, pt + 18.0 + bh + pb);
        let (d, pos) = (self.player.t.dur.max(0.001), self.player.pos());
        let mut used = false;
        if a > 0.01 {
            let old = ui.c.set_clip(Some(q.inter(&ui.c.clip_rect())));
            ui.c.grad(pc, 0.0, true, &[(0.0, hex(0x0a0912).a(0.0)), (0.55, hex(0x0a0912).a(0.88 * a)), (1.0, hex(0x0a0912).a(0.88 * a))]);
            // barre de position
            let sk = r(pc.x + px, pc.y + pt, pc.w - 2.0 * px, 18.0);
            let hot = ui.hot(sk) || ui.s.active == id("pSeek");
            if ui.hot(sk) {
                ui.s.hand = true;
                if ui.i.pressed {
                    ui.s.active = id("pSeek");
                }
            }
            let mut p = (pos / d) as f32;
            if ui.s.active == id("pSeek") {
                used = true;
                p = ((ui.mouse().0 - sk.x) / sk.w).clamp(0.0, 1.0);
                // Glissement : images fixes seules, la dernière position gagne ; la lecture reprend au lâcher.
                // Avant : un saut complet (vidéo + son relancés) à chaque image du geste.
                let t = p as f64 * d;
                if (t - pos).abs() > 0.03 || !self.p_scrub {
                    self.player.scrub(t);
                }
                self.p_scrub = true;
            } else if self.p_scrub {
                self.p_scrub = false;
                self.player.scrub_end();
            }
            let th = if hot { 5.0 } else { 3.0 };
            let tr = r(sk.x, sk.cy() - th / 2.0, sk.w, th);
            ui.c.rrect(tr, 2.0, pal::TEXT.a(0.14 * a));
            ui.c.rrect(r(tr.x, tr.y, tr.w * p, th), 2.0, pal::SIGNAL.a(a));
            // Marque-pages du clip (raccourci « Marquer un moment fort ») : un trait jaune par moment.
            for m in self.marks_of_current() {
                let mx = tr.x + tr.w * (m / d).clamp(0.0, 1.0) as f32;
                ui.c.rrect(r(mx - 1.5, sk.cy() - th / 2.0 - 4.0, 3.0, th + 8.0), 1.5, pal::WARN.a(a));
            }
            if hot {
                ui.c.circle(tr.x + tr.w * p, sk.cy(), 9.0, pal::SIGNAL.a(0.25 * a));
                ui.c.circle(tr.x + tr.w * p, sk.cy(), 6.0, pal::SIGNAL.a(a));
            }
            // rangée de commandes
            let ry = sk.bottom();
            let pbtn = |ui: &mut Ui, wid: u64, x: f32, w: f32, icon: Option<&'static str>, label: &str| -> bool {
                let b = r(x, ry, w, bh);
                let hit = ui.click(wid, b);
                if ui.hot(b) {
                    ui.c.rrect(b, 5.0, pal::TEXT.a(0.09 * a));
                }
                match icon {
                    Some(n) => ui.c.icon(n, b.x + (b.w - ic) / 2.0, b.y + (b.h - ic) / 2.0, ic, pal::TEXT.a(a)),
                    None => ui.c.text_in(b, 0, label, F::m(fs, 500), pal::TEXT.a(a)),
                }
                hit
            };
            let mut x = pc.x + px;
            if pbtn(ui, id("pPlay"), x, bw, Some(if playing { "pause" } else { "play" }), "") {
                self.player.toggle();
                used = true;
            }
            x += bw + cq(2.0, 1.0, 6.0);
            let f = F::m(fs, 400);
            x += ui.c.text(x, ry, bh, &dur(pos), f.wt(500), pal::TEXT.a(a));
            ui.c.text(x, ry, bh, &format!(" / {}", dur(self.player.t.dur)), f, pal::TEXT3.a(a));
            let mut rx = pc.right() - px - bw;
            if pbtn(ui, id("pFull"), rx, bw, Some(if self.fullscreen { "unfull" } else { "full" }), "") {
                self.set_fullscreen(!self.fullscreen);
                used = true;
            }
            if q.w > 440.0 {
                let vw = cq(48.0, 14.0, 90.0);
                rx -= vw + 4.0;
                let vr = r(rx, ry + (bh - 24.0) / 2.0, vw, 24.0);
                if ui.hot(vr) {
                    ui.s.hand = true;
                    if ui.i.pressed {
                        ui.s.active = id("pVol");
                    }
                }
                let mut v = if self.player.muted { 0.0 } else { self.player.vol };
                if ui.s.active == id("pVol") {
                    used = true;
                    v = ((ui.mouse().0 - vr.x - 5.0) / (vr.w - 10.0)).clamp(0.0, 1.0);
                    self.player.set_volume(v, v == 0.0);
                    if ui.i.released {
                        let _ = std::fs::write(crate::config::dir().join("volume.txt"), v.to_string());
                    }
                }
                let tr = r(vr.x, vr.cy() - 1.5, vr.w, 3.0);
                ui.c.rrect(tr, 1.5, pal::TEXT.a(0.18 * a));
                ui.c.rrect(r(tr.x, tr.y, tr.w * v, 3.0), 1.5, pal::TEXT.a(a));
                ui.c.circle(vr.x + 5.0 + (vr.w - 10.0) * v, vr.cy(), 5.0, pal::TEXT.a(a));
            }
            rx -= bw + 2.0;
            let quiet = self.player.muted || self.player.vol == 0.0;
            if pbtn(ui, id("pMute"), rx, bw, Some(if quiet { "mute" } else { "spk" }), "") {
                let (v, m) = if quiet { (if self.player.vol == 0.0 { 0.5 } else { self.player.vol }, false) } else { (self.player.vol, true) };
                self.player.set_volume(v, m);
                used = true;
            }
            if q.w > 300.0 {
                rx -= bw + 2.0;
                let label = format!("{}×", self.player.t.rate.to_string().replace('.', ","));
                if pbtn(ui, id("pRate"), rx, bw, None, &label) {
                    let i = RATES.iter().position(|x| (*x - self.player.t.rate).abs() < 0.01).unwrap_or(0);
                    self.player.set_rate(RATES[(i + 1) % RATES.len()]);
                    used = true;
                }
            }
            // gros bouton de lecture, à l'arrêt
            if !playing {
                let sz = cq(40.0, 11.0, 60.0);
                let big = r(q.cx() - sz / 2.0, q.cy() - sz / 2.0, sz, sz);
                let k = ui.anim(id("pBig"), if ui.hot(big) { 1.06 } else { 1.0 }, 0.15);
                ui.c.circle(big.cx(), big.cy(), sz / 2.0 * k, pal::SIGNAL.a(a));
                let isz = sz * 0.45 * k;
                ui.c.icon("play", big.cx() - isz / 2.0 + sz * 0.03, big.cy() - isz / 2.0, isz, pal::SIGNAL_INK.a(a));
                if ui.click(id("pBigB"), big) {
                    self.player.toggle();
                    used = true;
                }
            }
            // Aperçu du point survolé sur la barre de temps (dessiné en dernier, par-dessus les commandes).
            if hot {
                let mx = ui.mouse().0.clamp(sk.x, sk.right());
                let t = ((mx - sk.x) / sk.w).clamp(0.0, 1.0) as f64 * d;
                if let Some(path) = self.player.file.clone() {
                    if self.preview.show(ui, &self.cfg, &path, self.player.t.dur, t, mx, sk, q) {
                        self.wake_in(std::time::Duration::from_millis(300));
                    }
                }
            }
            ui.c.restore_clip(old);
        }
        // Clic sur l'image : lecture / pause. Double-clic : plein écran.
        if !used && ui.hot(q) && !pc.has(ui.mouse()) {
            if ui.i.dbl {
                self.set_fullscreen(!self.fullscreen);
            } else if ui.click(id("pImg"), q) {
                self.player.toggle();
            }
        }
        // Raccourcis (hors champ de texte) : Espace/K lecture, ← → 5 s, , . image par image, F plein écran, M son.
        if ui.s.focus == 0 && self.hk_wait.is_none() && !ui.i.ctrl && !ui.i.alt {
            for k in ui.i.keys.clone() {
                match k.as_str() {
                    "Space" | "KeyK" => self.player.toggle(),
                    "ArrowLeft" => self.player.seek(pos - 5.0),
                    "ArrowRight" => self.player.seek(pos + 5.0),
                    "Comma" | "Period" => {
                        self.player.pause();
                        self.player.seek(pos + if k == "Comma" { -1.0 / 60.0 } else { 1.0 / 60.0 });
                    }
                    "KeyF" => self.set_fullscreen(!self.fullscreen),
                    "KeyM" => {
                        let m = !self.player.muted;
                        self.player.set_volume(self.player.vol, m);
                    }
                    _ => {}
                }
            }
        }
    }

    /// Confirmation de suppression d'une vidéo (`n` = 1) ou de plusieurs. Renvoie le y sous le cadre.
    pub(crate) fn v5_del_confirm(&mut self, ui: &mut Ui, x: f32, y: f32, w: f32, n: usize) -> f32 {
        let perm = self.cfg.delete_permanent;
        let (qt, ht, bt) = match (perm, n > 1) {
            (true, false) => ("Supprimer définitivement cette vidéo ?".to_string(), "Elle ne passera pas par la Corbeille : impossible de la récupérer.", "Supprimer"),
            (true, true) => (format!("Supprimer définitivement ces {n} vidéos ?"), "Elles ne passeront pas par la Corbeille : impossible de les récupérer.", "Supprimer"),
            (false, false) => ("Mettre cette vidéo à la corbeille ?".to_string(), "Vous pourrez la récupérer depuis la corbeille de Windows.", "Mettre à la corbeille"),
            (false, true) => (format!("Mettre ces {n} vidéos à la corbeille ?"), "Vous pourrez les récupérer depuis la corbeille de Windows.", "Mettre à la corbeille"),
        };
        let hsp = md(ht, F::s(12.0, 400), pal::TEXT3, 500, pal::TEXT2);
        let hh = ui.c.para(0.0, 0.0, w - 24.0, 17.4, &hsp, false);
        // Question sur plusieurs lignes si la colonne est étroite (inspecteur).
        let qsp = vec![crate::gfx::Span { t: qt.clone(), f: F::s(13.0, 600), c: pal::TEXT }];
        let qh = ui.c.para(0.0, 0.0, w - 24.0, 19.0, &qsp, false);
        // Annuler passe sous le bouton principal s'il ne tient pas à côté.
        let (b1, b2) = (Ui::btn_w(bt, true, Btn::D), Ui::btn_w("Annuler", false, Btn::G));
        let stack = b1 + 8.0 + b2 > w - 24.0;
        let q = r(x, y, w, 12.0 + qh + hh + 10.0 + 18.0 + 12.0 + 32.0 + if stack { 40.0 } else { 0.0 } + 12.0);
        self.inline_box(ui, q);
        ui.c.para(q.x + 12.0, q.y + 12.0, w - 24.0, 19.0, &qsp, true);
        ui.c.para(q.x + 12.0, q.y + 12.0 + qh, w - 24.0, 17.4, &hsp, true);
        let cy = q.y + 22.0 + qh + hh;
        if ui.check(id("delAsk"), q.x + 12.0, cy + 2.0, 14.0, self.del_ask, false) {
            self.del_ask = !self.del_ask;
        }
        ui.c.text(q.x + 34.0, cy, 18.0, "Ne plus me demander", F::s(12.5, 400), pal::TEXT2);
        let by = cy + 30.0;
        // Entrée confirme : supprimer une série au clavier (Suppr puis Entrée).
        if ui.btn(id("delYes"), r(q.x + 12.0, by, b1, 32.0), bt, Some("trash"), Btn::D) || (ui.s.focus == 0 && ui.i.key("Enter")) {
            if self.del_ask {
                self.set("delete_confirm", json!(false));
            }
            self.do_delete();
        }
        let nq = if stack { r(q.x + 12.0, by + 40.0, b2, 32.0) } else { r(q.x + 20.0 + b1, by, b2, 32.0) };
        if ui.btn(id("delNo"), nq, "Annuler", None, Btn::G) || ui.i.key("Escape") {
            self.del_box = false;
        }
        q.bottom()
    }

    /// Colonne de gauche quand plusieurs vidéos sont cochées : nombre, taille, suppression groupée.
    fn v5_multi_panel(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32) -> f32 {
        let (n, total) = {
            let l = self.vids.as_deref().unwrap_or(&[]);
            let s = l.iter().filter(|v| self.v_multi.contains(&v.path));
            (s.clone().count(), s.map(|v| v.bytes).sum::<u64>())
        };
        let pl = if n > 1 { "s" } else { "" };
        ui.c.text(x, y, 19.5, &format!("{n} vidéo{pl} sélectionnée{pl}"), F::s(15.0, 600).ls(-0.01), pal::TEXT);
        y += 19.5 + 6.0;
        ui.c.text(x, y, 17.4, &bytes(total), F::m(12.0, 400), pal::TEXT2);
        y += 17.4 + 12.0;
        if self.del_box {
            y = self.v5_del_confirm(ui, x, y, w, n) + 12.0;
        } else {
            let b1 = Ui::btn_w("Supprimer", true, Btn::D);
            if ui.btn(id("mDel"), r(x, y, b1, 32.0), "Supprimer", Some("trash"), Btn::D) {
                self.ask_delete();
            }
            let b2 = Ui::btn_w("Désélectionner", false, Btn::G);
            // Colonne étroite : le second bouton passe dessous.
            let stack = b1 + 8.0 + b2 > w;
            let q2 = if stack { r(x, y + 40.0, b2, 32.0) } else { r(x + b1 + 8.0, y, b2, 32.0) };
            if ui.btn(id("mNone"), q2, "Désélectionner", None, Btn::G) {
                self.v_multi.clear();
            }
            y = q2.bottom() + 14.0;
        }
        y + ui.hint(x, y, w, "**Ctrl+clic** ajoute ou retire une vidéo, **Maj+clic** prend toute une série, **Ctrl+A** les prend toutes. **Suppr** supprime, **Échap** annule.")
    }

    /// Vue « Clips » façon logiciel de montage : clips par jour à gauche, lecteur au centre, inspecteur à droite.
    pub fn v5_tab_videos(&mut self, ui: &mut Ui, body: R) {
        // Liste demandée au premier affichage (page d'ouverture : `select_tab` n'a pas encore servi).
        if self.vids.is_none() && !self.home_asked {
            self.home_asked = true;
            self.send(Cmd::Videos);
        }
        let side = (body.w * 0.235).clamp(220.0, 280.0).floor();
        let left = r(body.x, body.y, side, body.h);
        let right = r(body.right() - side, body.y, side, body.h);
        let mid = r(left.right(), body.y, right.x - left.right(), body.h);
        self.v5_clip_list(ui, left);
        self.v5_clip_stage(ui, mid);
        self.v5_inspector(ui, right);
    }

    /// Colonne de gauche : en-tête (nombre, tout sélectionner, actualiser) et clips groupés par jour.
    fn v5_clip_list(&mut self, ui: &mut Ui, q: R) {
        ui.c.rect(q, pal::PANEL);
        ui.c.rect(r(q.right() - 1.0, q.y, 1.0, q.h), pal::LINE);
        let x = q.x + 16.0;
        let all_n = self.vids.as_ref().map_or(0, |l| l.len());
        // À droite de l'en-tête : Actualiser, puis Tout sélectionner (icônes, info-bulle au survol).
        let mut bx = q.right() - 1.0 - 10.0 - 34.0;
        let rq = r(bx, q.y + 14.0, 34.0, 32.0);
        if ui.btn(id("vRefresh"), rq, "", Some("refresh"), Btn::G) {
            self.send(Cmd::Videos);
        }
        self.tooltip(ui, id("vRefresh"), rq, "Actualiser");
        if all_n > 0 {
            bx -= 34.0 + 2.0;
            let all = self.v_multi.len() == all_n;
            let aq = r(bx, q.y + 14.0, 34.0, 32.0);
            let pressed = ui.btn(id("vAll"), aq, "", Some("check"), if all { Btn::P } else { Btn::G });
            self.tooltip(ui, id("vAll"), aq, if all { "Tout désélectionner" } else { "Tout sélectionner (Ctrl+A)" });
            let keyed = ui.s.focus == 0 && self.ren.is_none() && ui.i.ctrl && ui.i.key("KeyA");
            if pressed || keyed {
                self.v_multi = if all && pressed { Default::default() } else { self.vids.as_ref().unwrap().iter().map(|v| v.path.clone()).collect() };
            }
            // Suppr : la sélection, sinon la vidéo affichée (avec la confirmation habituelle).
            if ui.s.focus == 0 && self.ren.is_none() && !self.del_box && ui.i.key("Delete") && (!self.v_multi.is_empty() || self.v_sel.is_some()) {
                self.ask_delete();
            }
        }
        let tw = bx - 8.0 - x;
        ui.c.text_cut(x, q.y + 12.0, 22.0, tw, "Clips", F::s(15.0, 700).ls(-0.01), pal::TEXT);
        let count = match &self.vids {
            None => "Chargement…".to_string(),
            Some(l) if l.is_empty() => "Aucun clip".to_string(),
            Some(l) if !self.v_multi.is_empty() => format!("{} sur {} sélectionné{}", self.v_multi.len(), l.len(), if self.v_multi.len() > 1 { "s" } else { "" }),
            Some(l) => format!("{} clip{} · {}", l.len(), if l.len() > 1 { "s" } else { "" }, bytes(l.iter().map(|v| v.bytes).sum())),
        };
        ui.c.text_cut(x, q.y + 34.0, 16.0, tw, &count, F::s(12.0, 400), pal::TEXT3);
        ui.c.rect(r(q.x, q.y + 60.0, q.w - 1.0, 1.0), pal::LINE);
        let view = r(q.x, q.y + 61.0, q.w - 1.0, q.h - 61.0);
        if all_n == 0 {
            if self.vids.is_some() {
                let sp = md("Les clips apparaîtront ici, **rangés par jour**.", F::s(12.5, 400), pal::TEXT3, 600, pal::TEXT2);
                ui.c.para(x, view.y + 18.0, q.w - 32.0, 18.0, &sp, true);
            }
            return;
        }
        let clip = ui.scroll_begin(id("vlist"), view);
        let vis = ui.c.clip_rect();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let (today, yday) = (local(now).0, local(now.saturating_sub(86_400)).0);
        let (rx, rw) = (view.x + 8.0, view.w - 16.0 - 4.0);
        let mut y = view.y + 6.0;
        let mut prev = None;
        let boxed_all = !self.v_multi.is_empty();
        let (mut pick, mut ctx, mut tick) = (None, None, None);
        for i in 0..all_n {
            let (stem, name, rec, secs, date, size, sel, ticked) = {
                let v = &self.vids.as_ref().unwrap()[i];
                (v.stem.clone(), v.name.clone(), v.rec, v.secs, v.date, v.bytes, self.v_sel.as_ref() == Some(&v.path), self.v_multi.contains(&v.path))
            };
            let (day, hm) = local(date);
            // Un intertitre à chaque changement de jour (la liste arrive triée).
            if prev != Some(day) {
                prev = Some(day);
                if y + 30.0 >= vis.y && y <= vis.bottom() {
                    ui.sc(rx + 8.0, y + 4.0, 24.0, &day_label(day, today, yday), pal::OFF, 600);
                }
                y += 30.0;
            }
            let row = r(rx, y, rw, 56.0);
            y += 58.0;
            if row.bottom() < vis.y || row.y > vis.bottom() {
                continue; // hors de la vue : ni dessin ni miniature décodée
            }
            let sel = sel && self.v_multi.is_empty() || ticked;
            let hot = ui.hot(row);
            let bg = if sel { pal::RAISE } else if hot { pal::PANEL.mix(pal::RAISE, 0.5) } else { pal::PANEL };
            if sel || hot {
                ui.c.rrect(row, 8.0, bg);
            }
            if sel {
                ui.c.rrect(r(row.x, row.y + 12.0, 3.0, row.h - 24.0), 1.5, pal::SIGNAL);
            }
            // Petite miniature, durée par-dessus.
            let t = r(row.x + 10.0, row.y + 8.0, 71.0, 40.0);
            let (pw, ph) = ((t.w * ui.c.s).round() as u32, (t.h * ui.c.s).round() as u32);
            let drawn = match self.thumb(&stem, pw, ph) {
                Some(img) => {
                    ui.c.blit(img.data(), img.width(), img.height(), t.x, t.y);
                    ui.c.corners(t, 5.0, bg);
                    true
                }
                None => false,
            };
            if !drawn {
                scene(ui.c, t, 5.0);
            }
            ui.c.outline(t, 5.0, 1.0, if ticked { pal::SIGNAL } else { pal::LINE2 });
            let d = dur(secs);
            let df = F::m(10.0, 600);
            let dw = text_w(&d, df) + 8.0;
            let dq = r(t.right() - 3.0 - dw, t.bottom() - 3.0 - 15.0, dw, 15.0);
            ui.c.rrect(dq, 3.0, hex(0x0a0912).a(0.82));
            ui.c.text_in(dq, 0, &d, df, pal::TEXT);
            // Case à cocher sur la miniature : au survol, ou toujours dès qu'un clip est coché.
            let boxed = hot || boxed_all;
            let cb = r(t.x + 4.0, t.y + 4.0, 14.0, 14.0);
            if boxed {
                ui.c.rrect(cb.inset(-2.0), 4.0, hex(0x0a0912).a(0.7));
            }
            // Titre (jeu ou nom du fichier), puis REC, heure et taille.
            let tx = t.right() + 10.0;
            let stem_name = name.rsplit_once('.').map_or(name.as_str(), |(a, _)| a);
            ui.c.text_cut(tx, row.y + 9.0, 19.0, row.right() - 8.0 - tx, list_title(stem_name), F::s(13.0, 600), pal::TEXT);
            let mut mx = tx;
            if rec {
                mx += ui.c.text(mx, row.y + 29.0, 17.0, "REC", F::s(10.5, 700).ls(0.08), pal::REC) + 6.0;
            }
            ui.c.text_cut(mx, row.y + 29.0, 17.0, row.right() - 8.0 - mx, &format!("{hm} · {}", bytes(size)), F::m(11.5, 400), pal::TEXT3);
            // Souris sur la case : la ligne ne réagit pas (sinon cliquer la case ouvrait le clip).
            let on_box = boxed && ui.hot(cb.inset(-3.0));
            if boxed && ui.check(idn("vck", i), cb.x, cb.y, cb.w, ticked, false) {
                tick = Some(i);
            } else if !on_box && ui.click(idn("vc", i), row) {
                pick = Some(i);
            }
            if hot && ui.i.rpressed {
                ctx = Some(i);
            }
        }
        ui.scroll_end(id("vlist"), view, y + 10.0 - view.y, clip);
        // Ctrl+clic ou case : coche ou décoche. Maj+clic : toute la série depuis le dernier clip cliqué.
        let ctrl_pick = pick.filter(|_| ui.i.click_ctrl);
        let shift_pick = pick.filter(|_| ui.i.click_shift && !ui.i.click_ctrl);
        let paths: Vec<std::path::PathBuf> = if pick.is_some() || tick.is_some() { self.vids.as_ref().map_or(vec![], |l| l.iter().map(|v| v.path.clone()).collect()) } else { vec![] };
        if let Some(i) = tick.or(ctrl_pick) {
            // Première coche au Ctrl+clic : le clip affiché est pris aussi.
            if self.v_multi.is_empty() && tick.is_none() {
                self.v_multi.extend(self.v_sel.clone());
            }
            if !self.v_multi.remove(&paths[i]) {
                self.v_multi.insert(paths[i].clone());
            }
            self.v_anchor = Some(paths[i].clone());
            self.del_box = false;
        } else if let Some(i) = shift_pick {
            let anchor = self.v_anchor.as_ref().or(self.v_sel.as_ref());
            let from = anchor.and_then(|s| paths.iter().position(|p| p == s)).unwrap_or(i);
            self.v_multi = paths[from.min(i)..=from.max(i)].iter().cloned().collect();
            self.del_box = false;
        } else if let Some(i) = pick {
            // Clic simple : la sélection multiple s'efface, le clip s'ouvre dans le lecteur.
            self.v_multi.clear();
            self.v_anchor = Some(paths[i].clone());
            if self.v_sel.as_ref() != Some(&paths[i]) {
                self.pick(Some(paths[i].clone()));
            }
        }
        if let Some(i) = ctx {
            self.ctx = Some((self.vids.as_ref().unwrap()[i].path.clone(), ui.i.mouse));
        }
    }

    /// Colonne du centre : bandeau administrateur éventuel, titre du clip, grand lecteur et bande de temps.
    fn v5_clip_stage(&mut self, ui: &mut Ui, q: R) {
        let (x, w) = (q.x + 20.0, q.w - 40.0);
        let mut y = q.y + 16.0;
        // Pas en administrateur : une ligne compacte ; la croix la masque jusqu'au prochain lancement.
        if !self.elevated && !self.admin_note_closed {
            let on = self.cfg.admin_mode;
            let label = if on { "Relancer" } else { "Activer" };
            let bq = r(x, y, w, 38.0);
            ui.c.rrect(bq, 10.0, pal::WARN.a(0.07));
            ui.c.border(bq, 10.0, 1.0, pal::WARN.a(0.28));
            ui.c.icon("lock", bq.x + 12.0, bq.y + 11.0, 16.0, pal::WARN);
            let bw = Ui::btn_w(label, false, Btn::N.sm());
            let room = bq.w - 38.0 - bw - 8.0 - 34.0 - 10.0;
            let (bold, rest) = if on { ("Pas en administrateur", " : compteur FPS en jeu vide.") } else { ("Mode limité", " : compteur FPS en jeu vide.") };
            let tx = bq.x + 38.0 + ui.c.text(bq.x + 38.0, bq.y, bq.h, bold, F::s(12.5, 600), pal::TEXT);
            if tx + text_w(rest, F::s(12.5, 400)) <= bq.x + 38.0 + room {
                ui.c.text(tx, bq.y, bq.h, rest, F::s(12.5, 400), pal::TEXT3);
            }
            let tip = "Sans droits administrateur, le compteur FPS en jeu reste vide.";
            self.tooltip(ui, id("adm-tip"), r(bq.x, bq.y, room + 38.0, bq.h), tip);
            let busy = self.admin_busy;
            let go = ui.btn(id("adm-go"), r(bq.right() - 34.0 - 8.0 - bw, bq.y + 7.0, bw, 24.0), label, None, Btn::N.sm().off(busy));
            let close = ui.wbtn(id("adm-x"), r(bq.right() - 34.0, bq.y + 5.0, 28.0, 28.0), "x", false);
            if close {
                self.admin_note_closed = true;
            } else if go && on {
                self.send(Cmd::RelaunchAdmin);
            } else if go {
                self.admin_busy = true;
                self.send(Cmd::AdminMode(true));
            }
            y += 38.0 + 14.0;
        }
        if self.vids.as_ref().is_some_and(|l| l.is_empty()) {
            let mut ey = y + 24.0;
            ui.c.text(x, ey, 24.0, "Aucun clip pour l'instant", F::s(17.0, 600).ls(-0.015), pal::TEXT);
            ey += 34.0;
            let t = format!(
                "En jeu, appuyez sur **{}** pour garder les dernières {}, ou sur **{}** pour lancer un REC. Les clips apparaîtront à gauche.",
                self.hk[0].clone().unwrap_or_default(),
                dur_words(self.cfg.buffer_secs),
                self.hk[1].clone().unwrap_or_default()
            );
            let sp = md(&t, F::s(13.0, 400), pal::TEXT2, 600, pal::TEXT);
            ey += ui.c.para(x, ey, w.min(420.0), 18.9, &sp, true) + 12.0;
            if ui.btn(id("vEmpty"), r(x, ey, Ui::btn_w("Voir le dossier des clips", true, Btn::N), 32.0), "Voir le dossier des clips", Some("folder"), Btn::N) {
                let p = self.cfg.out_dir.clone();
                self.send(Cmd::Video(VideoAct::OpenFolder, p));
            }
            return;
        }
        // En-tête : CLIP / REC, titre et date du clip affiché.
        if let Some((name, rec, date, path)) = self.cur().map(|v| (v.name.clone(), v.rec, v.date, v.path.clone())) {
            let bw = self.badge(ui, x, y + 4.5, rec);
            self.game_tag(ui, x + bw + 4.0, y + 4.5, &path);
            let bw = bw + 4.0 + 17.0;
            let wd = when(date);
            let ww = text_w(&wd, F::s(12.5, 400));
            let stem = name.rsplit_once('.').map_or(name.as_str(), |(a, _)| a);
            ui.c.text_cut(x + bw + 10.0, y, 26.0, w - bw - 10.0 - ww - 16.0, stem, F::s(16.0, 700).ls(-0.01), pal::TEXT);
            ui.c.text(x + w - ww, y, 26.0, &wd, F::s(12.5, 400), pal::TEXT3);
        }
        y += 26.0 + 12.0;
        // Lecteur 16:9 le plus grand possible, bande de temps dessous.
        let strip_h = 44.0;
        let avail = q.bottom() - 18.0 - strip_h - 10.0 - y;
        let pw = w.min(avail * 16.0 / 9.0).floor().max(160.0);
        let ph = (pw * 9.0 / 16.0).round();
        // Lecteur et bande centrés dans la hauteur restante (comme un moniteur de montage).
        let y = y + ((avail - ph) / 2.0).max(0.0).floor();
        let pq = r(x + ((w - pw) / 2.0).floor(), y, pw, ph);
        self.v5_player_view(ui, pq, 8.0);
        self.v5_time_strip(ui, r(pq.x, pq.bottom() + 10.0, pq.w, strip_h));
    }

    /// Bande de temps graduée sous le lecteur : position, marque-pages, glisser pour se déplacer.
    fn v5_time_strip(&mut self, ui: &mut Ui, q: R) {
        let open = self.player.file.is_some();
        let d = if open { self.player.t.dur } else { self.cur().map_or(0.0, |v| v.secs) };
        ui.c.rrect(q, 6.0, pal::WELL);
        ui.c.border(q, 6.0, 1.0, pal::LINE);
        if d <= 0.0 {
            return;
        }
        let tr = r(q.x + 12.0, q.y, q.w - 24.0, q.h);
        let pos = if open { self.player.pos() } else { 0.0 };
        // Déplacement : appui puis glisser, images fixes pendant le geste, reprise au lâcher.
        if open {
            let hot = ui.hot(q);
            if hot {
                ui.s.hand = true;
                if ui.i.pressed {
                    ui.s.active = id("tlStrip");
                }
            }
            if ui.s.active == id("tlStrip") {
                let t = ((ui.mouse().0 - tr.x) / tr.w).clamp(0.0, 1.0) as f64 * d;
                if (t - pos).abs() > 0.03 || !self.tl_scrub {
                    self.player.scrub(t);
                }
                self.tl_scrub = true;
            } else if self.tl_scrub {
                self.tl_scrub = false;
                self.player.scrub_end();
            }
        }
        let p = (pos / d.max(0.001)).clamp(0.0, 1.0) as f32;
        let band = r(tr.x, q.y + 21.0, tr.w, q.h - 27.0);
        ui.c.rect(r(band.x, band.y, band.w * p, band.h), pal::SIGNAL.a(0.16));
        // Graduations : un repère légendé tous les `step`, quatre petits entre deux.
        let f = F::m(10.0, 400);
        let step = [1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1800.0, 3600.0].into_iter().find(|s| d / s * 46.0 <= tr.w as f64).unwrap_or(7200.0);
        let mut k = 0;
        loop {
            let t = k as f64 * step / 5.0;
            if t > d + 0.001 {
                break;
            }
            let tx = (tr.x + tr.w * (t / d) as f32).round();
            let major = k % 5 == 0;
            ui.c.rect(r(tx, if major { band.y } else { band.y + band.h * 0.55 }, 1.0, if major { band.h } else { band.h * 0.45 }), if major { pal::LINE2 } else { pal::LINE });
            if major {
                let l = dur(t);
                if tx + 3.0 + text_w(&l, f) <= tr.right() {
                    ui.c.text(tx + 3.0, q.y + 4.0, 15.0, &l, f, pal::TEXT3);
                }
            }
            k += 1;
        }
        if open {
            for m in self.marks_of_current() {
                let mx = tr.x + tr.w * (m / d).clamp(0.0, 1.0) as f32;
                ui.c.rrect(r(mx - 1.5, band.y, 3.0, band.h), 1.5, pal::WARN);
            }
        }
        let px = tr.x + tr.w * p;
        ui.c.rect(r(px - 1.0, q.y + 4.0, 2.0, q.h - 8.0), pal::SIGNAL);
        ui.c.circle(px, q.y + 6.0, 4.0, pal::SIGNAL);
    }

    /// Jeu d'un clip : son dossier (rangement par jeu), sinon le début du nom donné par Clipper.
    fn v5_clip_game(&self, path: &std::path::Path, name: &str) -> String {
        let folder = path.parent().and_then(|p| p.file_name()).map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
        if !folder.is_empty() && !folder.eq_ignore_ascii_case("clipper") && Some(path.parent().unwrap()) != Some(self.cfg.out_dir.as_path()) {
            return folder;
        }
        let stem = name.rsplit_once('.').map_or(name, |(a, _)| a);
        let t = crate::library::clip_title(stem);
        if t != stem { t.trim_end_matches(" REC").to_string() } else { "Non indiqué".to_string() }
    }

    /// Colonne de droite : propriétés et actions du clip (ou de la sélection), raccourcis clavier en bas.
    fn v5_inspector(&mut self, ui: &mut Ui, q: R) {
        ui.c.rect(q, pal::PANEL);
        ui.c.rect(r(q.x, q.y, 1.0, q.h), pal::LINE);
        let view = r(q.x + 1.0, q.y, q.w - 1.0, q.h);
        let clip = ui.scroll_begin(id("insp"), view);
        let (x, w) = (q.x + 18.0, q.w - 36.0);
        let mut y = q.y + 18.0;
        ui.sc(x, y, 16.0, "Inspecteur", pal::OFF, 600);
        y += 16.0 + 14.0;
        if !self.v_multi.is_empty() {
            y = self.v5_multi_panel(ui, x, y, w);
        } else if let Some((name, rec, secs, size, date, video, path)) = self.cur().map(|v| (v.name.clone(), v.rec, v.secs, v.bytes, v.date, v.video, v.path.clone())) {
            let sp = vec![crate::gfx::Span { t: name.clone(), f: F::s(15.0, 650).ls(-0.01), c: pal::TEXT }];
            y += ui.c.para(x, y, w, 20.0, &sp, true) + 12.0;
            let rows = [("Jeu", self.v5_clip_game(&path, &name)), ("Durée", dur(secs)), ("Taille", bytes(size)), ("Date", when(date)), ("Type", if rec { "REC".into() } else { "Clip".into() })];
            ui.c.rect(r(x, y, w, 1.0), pal::LINE);
            y += 1.0;
            for (l, v) in rows {
                let lf = F::s(11.0, 500).ls(0.11);
                let lu = l.to_uppercase();
                ui.c.text(x, y, 34.0, &lu, lf, pal::TEXT3);
                let f = F::s(13.0, 500);
                let vw = text_w(&v, f).min(w - text_w(&lu, lf) - 12.0);
                ui.c.text_cut(x + w - vw, y, 34.0, vw, &v, f, pal::TEXT);
                y += 34.0;
                ui.c.rect(r(x, y - 1.0, w, 1.0), pal::LINE);
            }
            y += 14.0;
            let open_folder = |me: &mut Front| me.send(Cmd::Video(VideoAct::OpenFolder, path.clone()));
            if !video {
                let bw = Ui::btn_w("Ouvrir le dossier", true, Btn::N);
                let (nh, (ax, ay)) = ui.note(x, y, w, Note::Err, "warn", "**Lecture impossible ici.** Ce fichier ne contient aucune image (clip AV1 enregistré avant la version 1.3.0, irrécupérable). Vous pouvez le supprimer.", 39.0);
                if ui.btn(id("vErrOpen"), r(ax, ay + 7.0, bw, 32.0), "Ouvrir le dossier", Some("folder"), Btn::N) {
                    open_folder(self);
                }
                y += nh + 12.0;
            }
            if let Some(mut text) = self.ren.take() {
                // Renommer : champ + boutons
                let bq = r(x, y, w, 12.0 + 16.0 + 10.0 + 34.0 + 10.0 + 32.0 + 12.0);
                self.inline_box(ui, bq);
                ui.sc(bq.x + 12.0, bq.y + 12.0, 16.0, "Nouveau nom", pal::TEXT3, 500);
                let enter = ui.text_field(id("renIn"), r(bq.x + 12.0, bq.y + 38.0, bq.w - 24.0, 34.0), &mut text);
                let b1 = Ui::btn_w("Renommer", false, Btn::P);
                let ok = ui.btn(id("renOk"), r(bq.x + 12.0, bq.y + 82.0, b1, 32.0), "Renommer", None, Btn::P) || enter;
                let no = ui.btn(id("renNo"), r(bq.x + 20.0 + b1, bq.y + 82.0, Ui::btn_w("Annuler", false, Btn::G), 32.0), "Annuler", None, Btn::G) || ui.i.key("Escape");
                if ok && !text.trim().is_empty() {
                    self.send(Cmd::Video(VideoAct::Rename(text.trim().to_string()), path.clone()));
                    // Le clip renommé reste choisi quand la liste revient (même nettoyage du nom que main.rs).
                    let clean: String = text.trim().chars().filter(|c| !r#"\/:*?"<>|"#.contains(*c)).collect();
                    let ext = path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
                    self.v_pending = Some(path.with_file_name(format!("{}.{ext}", clean.trim_end_matches(&format!(".{ext}")))));
                    ui.s.focus = 0;
                } else if no {
                    ui.s.focus = 0;
                } else {
                    self.ren = Some(text);
                }
                y = bq.bottom();
            } else if self.del_box {
                y = self.v5_del_confirm(ui, x, y, w, 1);
            } else {
                // Actions empilées, pleine largeur de la colonne.
                let st = Btn { left: true, ..Btn::N };
                let q1 = r(x, y, w, 34.0);
                if ui.btn(id("vRen"), q1, "Renommer", Some("pen"), st) {
                    self.ren = Some(name.rsplit_once('.').map_or(name.clone(), |(a, _)| a.to_string()));
                    // Nom déjà sélectionné, comme dans l'Explorateur : taper le remplace.
                    (ui.s.focus, ui.s.sel_all) = (id("renIn"), id("renIn"));
                }
                // Copie de moins de 10 Mo (limite de Discord sans Nitro), mise dans le presse-papier.
                let qd = r(x, y + 40.0, w, 34.0);
                if ui.btn(id("vDiscord"), qd, "Pour Discord", Some("dl"), st) {
                    self.send(Cmd::Video(VideoAct::Discord(10_000_000), path.clone()));
                }
                self.tooltip(ui, id("vDiscord"), qd, "Copie de moins de 10 Mo, prête à coller (Ctrl+V)");
                // Version 1080x1920 pour TikTok / Shorts : image entière sur fond flou (clic droit : recadrée au centre).
                let qv = r(x, y + 80.0, w, 34.0);
                if ui.btn(id("vVert"), qv, "Vertical", Some("screen"), st) {
                    self.send(Cmd::Video(VideoAct::Vertical(true), path.clone()));
                }
                self.tooltip(ui, id("vVert"), qv, "Version TikTok / Shorts (1080x1920), à côté du clip");
                let q2 = r(x, y + 120.0, w, 34.0);
                if ui.btn(id("vOpen"), q2, "Ouvrir le dossier", Some("folder"), st) {
                    open_folder(self);
                }
                let q3 = r(x, y + 168.0, w, 34.0);
                if ui.btn(id("vDel"), q3, "Supprimer", Some("trash"), Btn { left: true, ..Btn::D }) {
                    self.ask_delete();
                }
                y = q3.bottom();
            }
        } else {
            let t = if self.vids.is_none() { "Chargement…" } else { "Aucun clip choisi." };
            ui.c.text(x, y, 18.0, t, F::s(12.5, 400), pal::TEXT3);
            y += 18.0;
        }
        // Raccourcis clavier : calés en bas s'il reste la place, sinon à la suite.
        let keys: [(&str, &str); 7] = [
            ("Lecture / pause", "Espace"),
            ("Reculer / avancer 5 s", "←+→"),
            ("Image par image", ",+."),
            ("Plein écran", "F"),
            ("Couper le son", "M"),
            ("Tout sélectionner", "Ctrl+A"),
            ("Supprimer", "Suppr"),
        ];
        let kh = 16.0 + 10.0 + keys.len() as f32 * 28.0;
        let ky = (q.bottom() - 14.0 - kh).max(y + 28.0);
        ui.c.rect(r(x, ky - 14.0, w, 1.0), pal::LINE);
        ui.sc(x, ky, 16.0, "Raccourcis", pal::OFF, 600);
        let mut ry = ky + 26.0;
        for (label, k) in keys {
            let left = crate::front_theme5::keycaps(ui, x + w, ry + 14.0, k);
            ui.c.text_cut(x, ry, 28.0, left - 8.0 - x, label, F::s(12.5, 400), pal::TEXT2);
            ry += 28.0;
        }
        ui.scroll_end(id("insp"), view, ry + 12.0 - q.y, clip);
    }
}
