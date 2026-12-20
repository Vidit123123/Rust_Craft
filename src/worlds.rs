//! Per-world metadata (game mode) and world deletion. Pure file operations so they can be tested.
use std::io;
use std::path::{Path, PathBuf};

pub const MAX_WORLDS: u8 = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GameMode {
    Survival,
    Creative,
}

impl GameMode {
    pub fn label(self) -> &'static str {
        match self {
            GameMode::Survival => "SURVIVAL",
            GameMode::Creative => "CREATIVE",
        }
    }
}

/// Save folder of a world slot under `root` (slot 1 keeps its legacy `default` name).
pub fn dir_for_slot(root: &Path, slot: u8) -> PathBuf {
    if slot == 1 { root.join("default") } else { root.join(format!("world_{slot}")) }
}

/// Game mode of a saved world. Worlds without a mode file (made before creative mode existed)
/// are survival worlds.
pub fn read_mode(world_dir: &Path) -> GameMode {
    match std::fs::read_to_string(world_dir.join("mode.txt")) {
        Ok(s) if s.trim().eq_ignore_ascii_case("creative") => GameMode::Creative,
        _ => GameMode::Survival,
    }
}

pub fn write_mode(world_dir: &Path, mode: GameMode) -> io::Result<()> {
    std::fs::create_dir_all(world_dir)?;
    std::fs::write(
        world_dir.join("mode.txt"),
        match mode {
            GameMode::Survival => "survival\n",
            GameMode::Creative => "creative\n",
        },
    )
}

/// Permanently delete one world's folder. Only a valid slot can be named, so the path is always
/// `<root>/default` or `<root>/world_N` and nothing else can be removed.
pub fn delete_world(root: &Path, slot: u8) -> io::Result<()> {
    if !(1..=MAX_WORLDS).contains(&slot) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid world slot"));
    }
    let dir = dir_for_slot(root, slot);
    match std::fs::remove_dir_all(&dir) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("rc_worlds_{name}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn slot_one_keeps_legacy_folder_name() {
        let r = Path::new("saves");
        assert_eq!(dir_for_slot(r, 1), r.join("default"));
        assert_eq!(dir_for_slot(r, 4), r.join("world_4"));
    }

    #[test]
    fn mode_roundtrip_and_legacy_default() {
        let root = temp_root("mode");
        let d = dir_for_slot(&root, 2);
        assert_eq!(read_mode(&d), GameMode::Survival, "missing folder = survival");
        write_mode(&d, GameMode::Creative).unwrap();
        assert_eq!(read_mode(&d), GameMode::Creative);
        write_mode(&d, GameMode::Survival).unwrap();
        assert_eq!(read_mode(&d), GameMode::Survival);
        std::fs::write(d.join("mode.txt"), "garbage").unwrap();
        assert_eq!(read_mode(&d), GameMode::Survival);
    }

    #[test]
    fn delete_removes_only_that_world_with_nested_files() {
        let root = temp_root("delete");
        for slot in [1u8, 2, 3] {
            let d = dir_for_slot(&root, slot);
            std::fs::create_dir_all(d.join("chests")).unwrap();
            std::fs::write(d.join("chests").join("1_2_3.bin"), b"x").unwrap();
            std::fs::write(d.join("r.0.0.rcr"), b"region").unwrap();
        }
        delete_world(&root, 2).unwrap();
        assert!(!dir_for_slot(&root, 2).exists());
        assert!(dir_for_slot(&root, 1).join("r.0.0.rcr").exists());
        assert!(dir_for_slot(&root, 3).join("chests").exists());
        delete_world(&root, 1).unwrap();
        assert!(!dir_for_slot(&root, 1).exists());
        assert!(root.exists(), "saves root itself is never removed");
        delete_world(&root, 2).unwrap(); // already gone is fine
    }

    #[test]
    fn invalid_slots_are_refused() {
        let root = temp_root("invalid");
        std::fs::create_dir_all(root.join("default")).unwrap();
        assert!(delete_world(&root, 0).is_err());
        assert!(delete_world(&root, MAX_WORLDS + 1).is_err());
        assert!(root.join("default").exists());
    }
}
