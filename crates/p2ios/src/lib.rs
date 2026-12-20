//! iOS entry point. The window modules live in `p2game/src/main.rs` (bin-only); they are
//! included here by path so the desktop build is untouched. Their `crate::` references resolve to
//! this crate root, where `Args`, `open_map` and `map_list` are defined the same way as in main.rs.

#![allow(dead_code, unused_imports)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use p2game::config::BootConfig;
use p2game::envflags;
use p2game::level::World;
use upkg::Package;

#[path = "../../p2game/src/launch.rs"]
mod launch;
#[path = "../../p2game/src/sampler.rs"]
mod sampler;
#[path = "../../p2game/src/cinema_view.rs"]
mod cinema_view;
#[path = "../../p2game/src/cursor.rs"]
mod cursor;
#[path = "../../p2game/src/debug.rs"]
mod debug;
#[path = "../../p2game/src/devmenu.rs"]
mod devmenu;
#[path = "../../p2game/src/frontend.rs"]
mod frontend;
#[path = "../../p2game/src/progress.rs"]
mod progress;
#[path = "../../p2game/src/tour.rs"]
mod tour;
#[path = "../../p2game/src/realinput.rs"]
mod realinput;
#[path = "../../p2game/src/pilot.rs"]
mod pilot;
#[path = "../../p2game/src/rigs.rs"]
mod rigs;
#[path = "../../p2game/src/dynmesh.rs"]
mod dynmesh;
#[path = "../../p2game/src/smoke.rs"]
mod smoke;
#[path = "../../p2game/src/ui.rs"]
mod ui;
#[path = "../../p2game/src/mobile_cheats.rs"]
mod mobile_cheats;
#[path = "../../p2game/src/touchctl.rs"]
mod touchctl;
#[path = "../../p2game/src/perflog.rs"]
mod perflog;
#[path = "../../p2game/src/settings.rs"]
mod settings;
#[path = "../../p2game/src/splash.rs"]
mod splash;
#[path = "../../p2game/src/weapons.rs"]
mod weapons;
#[path = "../../p2game/src/window.rs"]
mod window;
#[path = "../../p2game/src/window_memory.rs"]
mod window_memory;
#[path = "../../p2game/src/zone_fog.rs"]
mod zone_fog;

/// Same fields as `Args` in `p2game/src/main.rs`.
pub struct Args {
    pub root: PathBuf,
    pub map: Option<String>,
    pub frames: u32,
    pub out: PathBuf,
    pub game_class: Option<String>,
    pub options: String,
    pub verbose: bool,
}

/// Copied from `p2game/src/main.rs`.
pub fn open_map(world: &World, name: &str) -> Option<Arc<Package>> {
    let p = Path::new(name);
    let path = if p.is_file() { Some(p.to_path_buf()) } else { world.files.path(p.file_stem()?.to_str()?).cloned() };
    let path = path?;
    Package::open(&path).ok().map(Arc::new)
}

pub(crate) fn map_list() -> Vec<String> {
    let root = find_game_root().unwrap_or_else(|| p2game::game_root(None));
    let Ok(cfg) = BootConfig::load(&upkg::ci::join(&root, "System")) else { return Vec::new() };
    let ext = cfg.map_ext.to_ascii_lowercase();
    let files = p2game::pkgindex::PackageFiles::new(&cfg.system_dir, &cfg.paths);
    let mut v: Vec<String> = files
        .files
        .values()
        .filter(|p| p.extension().is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(&ext)))
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
        .collect();
    v.sort_by_key(|s| s.to_ascii_lowercase());
    v.dedup_by_key(|s| s.to_ascii_lowercase());
    v
}

/// All map files from the ini search paths, sorted by name.
fn all_maps(world: &World) -> Vec<(String, PathBuf)> {
    let ext = world.cfg.map_ext.to_ascii_lowercase();
    let mut v: Vec<(String, PathBuf)> = world
        .files
        .files
        .iter()
        .filter(|(_, p)| p.extension().is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(&ext)))
        .map(|(k, p)| (p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| k.clone()), p.clone()))
        .collect();
    v.sort_by(|a, b| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()));
    v
}

/// Returns the iOS app's Documents directory (`$HOME/Documents`).
fn ios_documents_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Documents"))
}

fn is_valid_game_root(dir: &Path) -> bool {
    upkg::ci::join(dir, "System").is_dir() && upkg::ci::join(dir, "Maps").is_dir()
}

/// Searches standard subdirectories inside `$HOME/Documents` for the user-supplied POSTAL 2 files.
fn find_game_root() -> Option<PathBuf> {
    let docs = ios_documents_dir()?;
    let candidates = [
        docs.join("Postal2"),
        docs.join("POSTAL2Complete"),
        docs.join("POSTAL 2"),
        docs.join("Postal 2"),
        docs.join("POSTAL2"),
        docs.clone(),
    ];
    for c in candidates {
        if is_valid_game_root(&c) {
            return Some(c);
        }
    }
    // Also check one level deep inside Documents in case the user copied a differently named folder.
    if let Ok(entries) = std::fs::read_dir(&docs) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && is_valid_game_root(&p) {
                return Some(p);
            }
        }
    }
    None
}

/// C entry point invoked by `ios/src/main.m` once game files are verified.
#[unsafe(no_mangle)]
pub extern "C" fn postal2_ios_main() {
    crate::perflog::install_panic_hook();
    let Some(root) = find_game_root() else {
        eprintln!("POSTAL 2 game data not found in Documents/Postal2.");
        return;
    };
    run(root);
}

/// Same host setup as the windowed path of `p2game/src/main.rs`, minus the CLI.
fn run(root: PathBuf) {
    let out_dir = ios_documents_dir().map(|d| d.join("out")).unwrap_or_else(|| PathBuf::from("out"));
    let args = Args {
        root: root.clone(),
        map: None,
        frames: 60,
        out: out_dir,
        game_class: None,
        options: String::new(),
        verbose: false,
    };
    let system = upkg::ci::join(&root, "System");

    p2game::host::register_level_hook(p2game::physics::level_hook);
    // Skip background destination/music preload on iOS to stay well under iOS Jetsam RAM limits.
    // Windowed play: default output device (iOS CoreAudio backend through cpal/rodio).
    p2game::audio::install_with_device(args.root.clone());
    p2game::cinema::install(args.root.clone());
    p2game::ragdoll::install(args.root.clone());
    p2game::ai::install();
    p2game::demo::install();
    p2game::save::install(None);
    p2game::viewport::install();
    p2game::subtitles::install();
    p2game::clock::install();
    p2game::fx_glue::install(&args.root);

    let cfg = match BootConfig::load(&system) {
        Ok(cfg) => cfg,
        Err(e) => {
            eprintln!("Failed to load .ini files in {}: {e}", system.display());
            return;
        }
    };
    window::run(cfg, args);
}
