//! What the game writes down about its own start, so that a computer where it stops can tell why.
//! Every line is on the disk before the next step begins: the last one names where it ended.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

static FILE: Mutex<Option<(std::fs::File, Instant)>> = Mutex::new(None);

/// Goes on in `game-log.txt` in the first of the folders that can be written to; starts it again when it is long.
pub fn open(dirs: &[PathBuf]) {
    let Some(f) = dirs.iter().find_map(|d| fresh(d)) else { return };
    *FILE.lock().unwrap_or_else(|e| e.into_inner()) = Some((f, Instant::now()));
    note(&format!("Scandinavian Flick {} on {} {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH));
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        note(&format!("STOPPED: {p}"));
        usual(p);
    }));
}
fn fresh(dir: &Path) -> Option<std::fs::File> {
    let at = dir.join("game-log.txt");
    let long = std::fs::metadata(&at).is_ok_and(|m| m.len() > 200_000);
    let mut f = std::fs::OpenOptions::new().create(true).append(!long).write(true).truncate(long).open(at).ok()?;
    writeln!(f).ok()?;
    Some(f)
}

/// One line, with the seconds since the start and how much memory is free.
pub fn note(line: &str) {
    let mut f = FILE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((f, t)) = f.as_mut() {
        let _ = writeln!(f, "{:8.2} s{}  {line}", t.elapsed().as_secs_f64(), memory());
        let _ = f.sync_data();
    }
}

#[cfg(not(windows))]
fn memory() -> String {
    String::new()
}
/// Free and whole memory, and what may still be asked for, the swap file included.
#[cfg(windows)]
fn memory() -> String {
    #[repr(C)]
    struct Status {
        size: u32,
        load: u32,
        /// Memory, memory and swap file, addresses: whole and free of each; one more.
        of: [u64; 7],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(s: *mut Status) -> i32;
    }
    let mut s = Status { size: std::mem::size_of::<Status>() as u32, load: 0, of: [0; 7] };
    // SAFETY: the structure is laid out as Windows describes it (MEMORYSTATUSEX) and gives its own size.
    if unsafe { GlobalMemoryStatusEx(&mut s) } == 0 {
        return String::new();
    }
    let mb = |i: usize| s.of[i] >> 20;
    format!("  [{} of {} MB free, {} with swap]", mb(1), mb(0), mb(3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_earlier_starts() {
        let d = std::env::temp_dir().join(format!("flick-journal-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let none = d.join("is not there");
        let read = || std::fs::read_to_string(d.join("game-log.txt")).unwrap();
        open(&[none.clone(), d.clone()]);
        note("first");
        open(&[none.clone(), d.clone()]);
        note("second");
        assert!(read().contains("first\n") && read().ends_with("second\n"));
        std::fs::write(d.join("game-log.txt"), "x".repeat(300_000)).unwrap();
        open(&[none, d.clone()]);
        assert!(read().len() < 1000);
        *FILE.lock().unwrap() = None;
        std::fs::remove_dir_all(&d).unwrap();
    }
}
