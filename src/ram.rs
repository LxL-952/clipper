//! Buffer en RAM (réglage « buffer_ram ») : ffmpeg écrit chaque segment dans un tube nommé au lieu d'un
//! fichier, Clipper le garde en mémoire. Rien n'est écrit sur le disque entre deux clips. Y vont seulement :
//! les segments d'un REC en cours (un long REC ne tiendrait pas en RAM) et, le temps d'assembler un clip,
//! les copies des segments qu'il emporte (capture.rs, `take`).
//! Les segments gardent leur nom de fichier (dossier du buffer + numéro) : le reste de capture.rs les voit
//! comme ceux du disque.
use std::collections::BTreeMap;
use std::io::Read;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

static ON: AtomicBool = AtomicBool::new(false);
/// Segments en mémoire par numéro ; le dernier grossit pendant que ffmpeg l'écrit.
static SEGS: Mutex<BTreeMap<u64, Vec<u8>>> = Mutex::new(BTreeMap::new());

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Mode choisi au lancement de la capture. Hors mode RAM, la mémoire est rendue tout de suite.
pub fn set(on: bool) {
    ON.store(on, Ordering::Relaxed);
    if !on {
        clear();
    }
}

pub fn clear() {
    std::mem::take(&mut *SEGS.lock().unwrap());
}

pub fn numbers() -> Vec<u64> {
    SEGS.lock().unwrap().keys().copied().collect()
}

pub fn len(n: u64) -> Option<u64> {
    SEGS.lock().unwrap().get(&n).map(|v| v.len() as u64)
}

/// Copie des octets déjà reçus du segment `n`.
pub fn bytes(n: u64) -> Option<Vec<u8>> {
    SEGS.lock().unwrap().get(&n).cloned()
}

pub fn remove(n: u64) {
    // Mémoire libérée hors du verrou.
    let v = SEGS.lock().unwrap().remove(&n);
    drop(v);
}

pub fn truncate(n: u64, at: usize) {
    if let Some(v) = SEGS.lock().unwrap().get_mut(&n) {
        v.truncate(at);
        v.shrink_to_fit();
    }
}

/// Tubes d'un lancement de ffmpeg. Arrêt : après la fin de ffmpeg, `drop` (le fil se termine).
pub struct Server {
    stop: Arc<AtomicBool>,
    /// Tube que le fil attend (ConnectNamedPipe) : ouvert par `drop` pour le libérer.
    waiting: Arc<Mutex<String>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let name = self.waiting.lock().unwrap().clone();
        let _ = std::fs::OpenOptions::new().write(true).open(name);
    }
}

/// Tubes des segments `start`, `start + 1`… Rend le modèle de nom à donner à ffmpeg (« %010d »).
/// `dir` et `rec_from` : un segment fini qui appartient au REC en cours part sur le disque, sous son nom.
pub fn serve(start: u64, dir: PathBuf, rec_from: Arc<Mutex<Option<u64>>>) -> Option<(Server, String)> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let base = format!(r"\\.\pipe\clipper-buf-{}-{}-", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed));
    let name = move |n: u64| format!("{base}{n:010}.ts");
    let template = name(0).replace("0000000000.ts", "%010d.ts");
    let mut cur = create(&name(start))?;
    let (stop, waiting) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(name(start))));
    let (s, w) = (stop.clone(), waiting.clone());
    std::thread::spawn(move || {
        let mut n = start;
        loop {
            // Attend que ffmpeg ouvre ce segment. Le tube du suivant existe dès maintenant : ffmpeg l'ouvre
            // juste après avoir fermé celui-ci, sans jamais attendre Clipper.
            unsafe { windows_sys::Win32::System::Pipes::ConnectNamedPipe(cur.as_raw_handle() as _, std::ptr::null_mut()) };
            if s.load(Ordering::Relaxed) {
                break;
            }
            let Some(next) = create(&name(n + 1)) else { break };
            *w.lock().unwrap() = name(n + 1);
            SEGS.lock().unwrap().insert(n, Vec::with_capacity(1 << 20));
            let mut buf = vec![0u8; 1 << 16];
            // Fin du segment (ou ffmpeg arrêté) : lecture à 0.
            while let Ok(k @ 1..) = cur.read(&mut buf) {
                if let Some(v) = SEGS.lock().unwrap().get_mut(&n) {
                    v.extend_from_slice(&buf[..k]);
                }
            }
            finish(n, &dir, &rec_from);
            cur = next;
            n += 1;
            if s.load(Ordering::Relaxed) {
                break;
            }
        }
    });
    Some((Server { stop, waiting }, template))
}

/// Segment fermé : vide, retiré ; d'un REC en cours, écrit sur le disque puis rendu à la mémoire.
fn finish(n: u64, dir: &std::path::Path, rec_from: &Mutex<Option<u64>>) {
    let size = len(n).unwrap_or(0);
    if size == 0 {
        return remove(n);
    }
    // Le Vec a grandi par doublements : rendu à sa taille (sinon jusqu'à 2 fois la RAM annoncée).
    if let Some(v) = SEGS.lock().unwrap().get_mut(&n) {
        v.shrink_to_fit();
    }
    if rec_from.lock().unwrap().is_some_and(|f| n >= f) {
        // Copie hors du verrou : le segment suivant arrive pendant l'écriture. Retiré de la mémoire
        // seulement une fois sur le disque (jamais absent des deux).
        if let Some(data) = bytes(n) {
            if std::fs::write(dir.join(format!("{n:010}.ts")), data).is_ok() {
                remove(n);
            }
        }
    }
}

fn create(name: &str) -> Option<std::fs::File> {
    use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_INBOUND;
    use windows_sys::Win32::System::Pipes::{CreateNamedPipeW, PIPE_TYPE_BYTE, PIPE_WAIT};
    let w: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    // Tampon d'entrée de 4 Mo : ffmpeg n'attend pas Clipper.
    let h = unsafe { CreateNamedPipeW(w.as_ptr(), PIPE_ACCESS_INBOUND, PIPE_TYPE_BYTE | PIPE_WAIT, 1, 0, 4 << 20, 0, std::ptr::null()) };
    (h != windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE).then(|| unsafe { std::fs::File::from_raw_handle(h as _) })
}
