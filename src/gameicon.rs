//! Dernier jeu clippé et son icône (celle de son exe, le vrai logo du jeu), pour la barre latérale.
//! Retenu au moment du clip (main.rs, `game_folder`) dans « jeu.txt » (nom du dossier) et « jeu.bgra »
//! (icône 64x64, 8 octets d'en-tête puis BGRA) à côté de la configuration : relu par la fenêtre à l'ouverture.
use std::path::PathBuf;

const SIZE: u32 = 64;

fn files() -> (PathBuf, PathBuf) {
    let d = crate::config::dir();
    (d.join("jeu.txt"), d.join("jeu.bgra"))
}

/// Chemin complet de l'exe du processus `pid`.
fn exe_path(pid: u32) -> Option<PathBuf> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n) != 0;
        CloseHandle(h);
        ok.then(|| PathBuf::from(String::from_utf16_lossy(&buf[..n as usize])))
    }
}

/// Icône principale d'un exe en 64x64, BGRA (alpha non prémultiplié).
fn icon_bgra(exe: &std::path::Path) -> Option<Vec<u8>> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO, PrivateExtractIconsW};
    let wide: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    let mut path = [0u16; 260];
    path[..wide.len().min(260)].copy_from_slice(&wide[..wide.len().min(260)]);
    unsafe {
        let mut icon: HICON = std::ptr::null_mut();
        let mut id = 0u32;
        if PrivateExtractIconsW(path.as_ptr(), 0, SIZE as i32, SIZE as i32, &mut icon, &mut id, 1, 0) != 1 || icon.is_null() {
            return None;
        }
        let mut ii: ICONINFO = std::mem::zeroed();
        let got = GetIconInfo(icon, &mut ii) != 0;
        let mut out = None;
        if got && !ii.hbmColor.is_null() {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = SIZE as i32;
            bi.bmiHeader.biHeight = -(SIZE as i32); // de haut en bas
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            bi.bmiHeader.biCompression = BI_RGB;
            let mut px = vec![0u8; (SIZE * SIZE * 4) as usize];
            if GetDIBits(dc, ii.hbmColor, 0, SIZE, px.as_mut_ptr().cast(), &mut bi, DIB_RGB_COLORS) == SIZE as i32 {
                // Vieille icône sans canal alpha : opaque.
                if px.chunks_exact(4).all(|p| p[3] == 0) {
                    px.chunks_exact_mut(4).for_each(|p| p[3] = 255);
                }
                out = Some(px);
            }
            DeleteDC(dc);
        }
        if got {
            DeleteObject(ii.hbmColor);
            DeleteObject(ii.hbmMask);
        }
        DestroyIcon(icon);
        out
    }
}

/// Icône d'un jeu donné, gardée pour toujours : « jeux\<dossier>.bgra » (miniatures de Mes vidéos).
fn game_file(folder: &str) -> PathBuf {
    crate::config::dir().join("jeux").join(format!("{folder}.bgra"))
}

/// Jeu du dernier clip (`folder` : son dossier, `pid` : son processus). Écrit seulement ce qui manque.
pub fn remember(folder: &str, pid: u32) {
    let (txt, img) = files();
    let per_game = game_file(folder);
    let same = std::fs::read_to_string(&txt).is_ok_and(|t| t.trim() == folder) && img.exists();
    let _ = std::fs::write(&txt, folder);
    if same && per_game.exists() {
        return;
    }
    let Some(px) = exe_path(pid).and_then(|p| icon_bgra(&p)) else {
        let _ = std::fs::remove_file(&img);
        return;
    };
    let mut data = Vec::with_capacity(8 + px.len());
    data.extend_from_slice(&SIZE.to_le_bytes());
    data.extend_from_slice(&SIZE.to_le_bytes());
    data.extend_from_slice(&px);
    let _ = std::fs::create_dir_all(per_game.parent().unwrap_or(&img));
    let _ = std::fs::write(&per_game, &data);
    let _ = std::fs::write(&img, data);
}

/// Icône du jeu `folder` (dossier du clip), si ce jeu a déjà été clippé : posée sur `bg`, à la taille `px`.
pub fn load_game(folder: &str, px: u32, bg: crate::gfx::Col) -> Option<tiny_skia::Pixmap> {
    decode(&std::fs::read(game_file(folder)).ok()?, px, bg)
}

/// Nom du dernier jeu clippé et son icône posée sur `bg` (opaque, prête pour `Canvas::blit`), à la taille `px`.
pub fn load(px: u32, bg: crate::gfx::Col) -> Option<(String, Option<tiny_skia::Pixmap>)> {
    let (txt, img) = files();
    let name = std::fs::read_to_string(txt).ok()?.trim().to_string();
    // Dernier jeu d'avant les icônes par jeu : son icône devient aussi la sienne (une seule copie).
    if !name.is_empty() && !game_file(&name).exists() && img.exists() {
        let _ = std::fs::create_dir_all(game_file(&name).parent().unwrap_or(&img));
        let _ = std::fs::copy(&img, game_file(&name));
    }
    if name.is_empty() {
        return None;
    }
    Some((name, std::fs::read(img).ok().and_then(|b| decode(&b, px, bg))))
}

/// Fichier d'icône (8 octets de taille puis BGRA) mélangé sur `bg` et mis à `px` de côté.
fn decode(b: &[u8], px: u32, bg: crate::gfx::Col) -> Option<tiny_skia::Pixmap> {
    let w = u32::from_le_bytes(b.get(0..4)?.try_into().ok()?);
    let h = u32::from_le_bytes(b.get(4..8)?.try_into().ok()?);
    let src = b.get(8..8 + (w * h * 4) as usize)?;
    let mut pm = tiny_skia::Pixmap::new(w, h)?;
    // Mélange sur la couleur de fond (le tampon de la fenêtre est en BGRA, comme l'icône).
    let c = [bg.2, bg.1, bg.0];
    for (d, s) in pm.data_mut().chunks_exact_mut(4).zip(src.chunks_exact(4)) {
        let a = u32::from(s[3]);
        for k in 0..3 {
            d[k] = ((u32::from(s[k]) * a + u32::from(c[k]) * (255 - a)) / 255) as u8;
        }
        d[3] = 255;
    }
    if px == w { Some(pm) } else { crate::gfx::fit_cover(&pm, px, px) }
}

#[cfg(test)]
mod tests {
    /// Icône d'un exe de Windows : 64x64, pas toute transparente. CLIPPER_ICON=chemin d'un exe : son icône
    /// est aussi écrite en BGRA dans CLIPPER_SHOTS (pour la regarder).
    #[test]
    fn extracts_an_exe_icon() {
        let exe = std::env::var("CLIPPER_ICON").unwrap_or_else(|_| r"C:\Windows\explorer.exe".into());
        let px = super::icon_bgra(std::path::Path::new(&exe)).expect("icône");
        assert_eq!(px.len(), 64 * 64 * 4);
        assert!(px.chunks_exact(4).any(|p| p[3] > 0));
        if let Ok(dir) = std::env::var("CLIPPER_SHOTS") {
            std::fs::write(std::path::Path::new(&dir).join("icon.bgra"), &px).unwrap();
        }
    }
}
