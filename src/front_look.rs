//! Onglet « Apparence » (le même dans chaque thème) : les mises en page de front::THEMES, chacune en
//! carte avec un aperçu schématique. Un clic l'applique tout de suite.
use crate::front::{Front, THEMES};
use crate::gfx::{Canvas, Col, F, R, Span, hex, pal, r};
use crate::widgets::{Ui, id, idn};
use serde_json::json;

/// Une ligne par thème, dans l'ordre de THEMES.
const ABOUT: [&str; 6] = [
    "L'accueil remplit la fenêtre, menu flottant en haut.",
    "Menu à gauche, sous-pages rangées dessous.",
    "Onglets en haut, comme un navigateur.",
    "Fine colonne d'icônes à gauche : le plus de place au contenu.",
    "Le lecteur et tes clips d'abord, les réglages à côté.",
    "La toute première interface, en orange et vert.",
];

/// Couleurs fixes de l'aperçu OG (hors palette : il garde ses couleurs quel que soit le thème actif).
const OG_ORANGE: Col = hex(0xff7a2f);
const OG_GREEN: Col = hex(0x5bd67a);

impl Front {
    pub fn tab_look(&mut self, ui: &mut Ui, body: R) {
        let clip = ui.scroll_begin(id("look"), body);
        let (x, w) = (body.x + 28.0, body.w - 66.0);
        let mut y = body.y + 22.0;
        ui.c.text(x, y, 28.0, "Apparence", F::s(20.0, 600), pal::TEXT);
        y += 34.0;
        y += ui.hint(x, y, w, "Choisis la mise en page de Clipper. Elle change tout de suite ; réglages et clips restent les mêmes.") + 18.0;
        let cols = if w >= 760.0 { 3 } else { 2 };
        let gap = 16.0;
        let cw = ((w - gap * (cols - 1) as f32) / cols as f32).floor();
        // Hauteur commune : la plus longue description (deux lignes au plus).
        let lh = 17.4;
        let desc = |c: &mut Canvas, i: usize, x: f32, y: f32, draw: bool| c.para(x, y, cw - 28.0, lh, &[Span { t: ABOUT[i].into(), f: F::s(12.5, 400), c: pal::TEXT3 }], draw);
        let dh = (0..THEMES.len()).map(|i| desc(ui.c, i, 0.0, 0.0, false)).fold(0.0, f32::max);
        // Aperçus réduits pour que toutes les cartes tiennent sans défiler (jamais sous 70 px).
        let rows = THEMES.len().div_ceil(cols);
        let text_h = 12.0 + 14.0 + 20.0 + 6.0 + dh + 14.0;
        let room = (body.y + body.h - 16.0 - y - gap * (rows - 1) as f32) / rows as f32 - text_h;
        let ph = room.clamp(70.0, cw * 0.52).round();
        let ch = ph + text_h;
        for (i, (key, name)) in THEMES.iter().enumerate() {
            let q = r(x + (cw + gap) * (i % cols) as f32, y + (ch + gap) * (i / cols) as f32, cw, ch);
            let on = self.cfg.theme == *key;
            let hot = ui.hot(q);
            if ui.click(idn("look", i), q) && !on {
                self.set("theme", json!(key));
            }
            ui.c.rrect(q, 10.0, if hot && !on { pal::RAISE } else { pal::PANEL });
            ui.c.border(q, 10.0, if on { 2.0 } else { 1.0 }, if on { pal::SIGNAL } else { pal::LINE });
            let p = r(q.x + 12.0, q.y + 12.0, cw - 24.0, ph);
            sketch(ui.c, key, p);
            let ty = p.y + ph + 14.0;
            ui.c.text(q.x + 14.0, ty, 20.0, name, F::s(14.0, 600), pal::TEXT);
            if on {
                ui.c.icon("check", q.x + cw - 32.0, ty + 1.0, 18.0, pal::SIGNAL);
            }
            desc(ui.c, i, q.x + 14.0, ty + 26.0, true);
        }
        y += (ch + gap) * rows as f32;
        ui.scroll_end(id("look"), body, y + 12.0 - body.y, clip);
    }
}

/// Plan simplifié d'une mise en page dans `p` : fond, barres de navigation, contenu.
fn sketch(c: &mut Canvas, key: &str, p: R) {
    let (bg, block, line) = (pal::WELL, pal::RAISE, pal::LINE2);
    // Violet hors de gfx::OG_MAP : ces aperçus gardent leur vraie couleur même en thème OG.
    let acc = if key == "og" { OG_ORANGE } else { hex(0x9a87ff) };
    c.rrect(p, 6.0, bg);
    let u = p.h / 10.0;
    // Zone de contenu : un grand bloc (image) et deux lignes de texte.
    let content = |c: &mut Canvas, a: R| {
        c.rrect(r(a.x, a.y, a.w, a.h * 0.62), 4.0, block);
        c.rrect(r(a.x, a.y + a.h * 0.72, a.w * 0.55, u * 0.45), 2.0, line);
        c.rrect(r(a.x, a.y + a.h * 0.72 + u * 0.8, a.w * 0.35, u * 0.45), 2.0, line);
    };
    let pad = u * 0.7;
    match key {
        // Menu flottant centré au-dessus d'une grande image.
        "v4" => {
            c.rrect(r(p.x + pad, p.y + pad, p.w - pad * 2.0, p.h - pad * 2.0), 4.0, block);
            let bw = p.w * 0.46;
            c.rrect(r(p.x + (p.w - bw) / 2.0, p.y + pad * 1.6, bw, u * 0.9), u * 0.45, bg);
            c.rrect(r(p.x + (p.w - bw) / 2.0 + u * 0.3, p.y + pad * 1.6 + u * 0.2, bw * 0.2, u * 0.5), u * 0.25, acc);
        }
        // Barre latérale avec ses entrées, l'active en couleur.
        "v1" | "og" => {
            let sw = p.w * 0.26;
            c.rrect(r(p.x, p.y, sw, p.h), 6.0, pal::PANEL);
            for k in 0..5 {
                let ey = p.y + pad + k as f32 * u * 1.3;
                c.rrect(r(p.x + pad, ey, sw - pad * 2.0, u * 0.8), 2.0, if k == 1 { acc } else { line });
            }
            if key == "og" {
                c.rrect(r(p.x + pad, p.y + p.h - pad - u * 1.4, sw - pad * 2.0, u * 1.4), 3.0, OG_GREEN.a(0.28));
            }
            content(c, r(p.x + sw + pad, p.y + pad, p.w - sw - pad * 2.0, p.h - pad * 2.0));
        }
        // Onglets en haut, l'actif souligné.
        "v2" => {
            c.rrect(r(p.x, p.y, p.w, u * 1.8), 6.0, pal::PANEL);
            for k in 0..5 {
                let tx = p.x + pad + k as f32 * p.w * 0.15;
                c.rrect(r(tx, p.y + u * 0.6, p.w * 0.11, u * 0.5), 2.0, if k == 0 { acc } else { line });
            }
            c.rect(r(p.x + pad, p.y + u * 1.6, p.w * 0.11, 2.0), acc);
            content(c, r(p.x + pad, p.y + u * 2.6, p.w - pad * 2.0, p.h - u * 2.6 - pad));
        }
        // Rail d'icônes : des points dans une colonne fine.
        "v3" => {
            let sw = p.w * 0.09;
            c.rrect(r(p.x, p.y, sw, p.h), 6.0, pal::PANEL);
            for k in 0..5 {
                let d = sw * 0.5;
                c.rrect(r(p.x + (sw - d) / 2.0, p.y + pad + k as f32 * u * 1.4, d, d), d / 2.0, if k == 0 { acc } else { line });
            }
            content(c, r(p.x + sw + pad, p.y + pad, p.w - sw - pad * 2.0, p.h - pad * 2.0));
        }
        // Grand lecteur, puis la bande des clips.
        _ => {
            c.rrect(r(p.x, p.y, p.w, u * 1.4), 6.0, pal::PANEL);
            c.rrect(r(p.x + pad, p.y + u * 0.45, p.w * 0.12, u * 0.5), 2.0, acc);
            c.rrect(r(p.x + pad, p.y + u * 2.0, p.w - pad * 2.0, u * 5.0), 4.0, block);
            let tw = (p.w - pad * 2.0 - u * 0.6 * 3.0) / 4.0;
            for k in 0..4 {
                c.rrect(r(p.x + pad + k as f32 * (tw + u * 0.6), p.y + u * 7.5, tw, u * 1.8), 3.0, if k == 0 { acc.a(0.45) } else { line });
            }
        }
    }
}
