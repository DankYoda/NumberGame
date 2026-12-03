//! Saving and loading adventures across multiple save slots.
//!
//! Each slot is stored as pretty-printed JSON in the user's application data directory. Writes go
//! to a temporary file first and are renamed into place so an interrupted write never corrupts an
//! existing save.

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::hero::Hero;
use crate::world::{World, WorldSave};

/// How many save slots the player can keep at once.
pub const SLOT_COUNT: usize = 3;
/// Save file schema version.
pub const SAVE_VERSION: u32 = 1;

/// Everything needed to restore an adventure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveData {
    pub version: u32,
    pub hero: Hero,
    pub wins: u32,
    #[serde(default)]
    pub bank: u32,
    pub world: WorldSave,
}

impl SaveData {
    pub fn capture(hero: &Hero, wins: u32, bank: u32, world: &World) -> Self {
        SaveData {
            version: SAVE_VERSION,
            hero: hero.clone(),
            wins,
            bank,
            world: world.to_save(),
        }
    }
}

/// What's currently sitting in one save slot on disk.
#[derive(Debug, Clone)]
pub enum SlotState {
    Empty,
    Occupied(Box<SaveData>),
    Corrupted(String),
}

impl SlotState {
    pub fn is_occupied(&self) -> bool {
        matches!(self, SlotState::Occupied(_))
    }
}

/// Reads and writes save slots in a directory on disk.
#[derive(Debug, Clone)]
pub struct SaveStore {
    dir: PathBuf,
}

impl SaveStore {
    pub fn new() -> Self {
        SaveStore { dir: Self::default_dir() }
    }

    #[cfg(test)]
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        SaveStore { dir: dir.into() }
    }

    /// Standard per-user data directory for Eldmere saves.
    fn default_dir() -> PathBuf {
        #[cfg(target_os = "macos")]
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join("Library/Application Support/Eldmere/saves");
        }
        #[cfg(target_os = "windows")]
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("Eldmere").join("saves");
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
                return PathBuf::from(xdg).join("eldmere/saves");
            }
            if let Some(home) = std::env::var_os("HOME") {
                return PathBuf::from(home).join(".local/share/eldmere/saves");
            }
        }
        PathBuf::from("saves")
    }

    pub fn slot_path(&self, slot: usize) -> PathBuf {
        self.dir.join(format!("slot-{}.json", slot + 1))
    }

    /// Writes `data` atomically to `slot`.
    pub fn save(&self, slot: usize, data: &SaveData) -> Result<(), String> {
        if slot >= SLOT_COUNT {
            return Err(format!("invalid save slot {}", slot + 1));
        }
        fs::create_dir_all(&self.dir).map_err(|e| format!("couldn't create save folder: {e}"))?;
        let json = serde_json::to_string_pretty(data).map_err(|e| format!("couldn't serialize save: {e}"))?;
        let path = self.slot_path(slot);
        let tmp = self.dir.join(format!("slot-{}.json.tmp", slot + 1));
        fs::write(&tmp, json).map_err(|e| format!("couldn't write save file: {e}"))?;
        fs::rename(&tmp, &path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("couldn't finalize save file: {e}")
        })
    }

    /// Reads `slot` from disk, never panicking on missing or unreadable files.
    pub fn load(&self, slot: usize) -> SlotState {
        if slot >= SLOT_COUNT {
            return SlotState::Empty;
        }
        let path = self.slot_path(slot);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => return SlotState::Empty,
            Err(e) => return SlotState::Corrupted(format!("couldn't read save: {e}")),
        };
        let mut data: SaveData = match serde_json::from_str(&text) {
            Ok(data) => data,
            Err(e) => return SlotState::Corrupted(format!("save file is damaged: {e}")),
        };
        if data.version == 0 || data.version > SAVE_VERSION {
            return SlotState::Corrupted(format!("unsupported save version {}", data.version));
        }
        data.hero.max_hp = data.hero.max_hp.max(1);
        data.hero.hp = data.hero.hp.clamp(1, data.hero.max_hp);
        SlotState::Occupied(Box::new(data))
    }

    /// Loads every save slot in order.
    pub fn load_all(&self) -> [SlotState; SLOT_COUNT] {
        std::array::from_fn(|slot| self.load(slot))
    }

    /// Removes a save slot from disk. Succeeds if the slot is already empty.
    pub fn delete(&self, slot: usize) -> Result<(), String> {
        if slot >= SLOT_COUNT {
            return Err(format!("invalid save slot {}", slot + 1));
        }
        match fs::remove_file(self.slot_path(slot)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("couldn't delete save: {e}")),
        }
    }
}

impl Default for SaveStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hero::Gender;
    use crate::shop::Supply;
    use crate::world::{Dir, Pos, Zone};
    use rand::rngs::StdRng;
    use rand::SeedableRng;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_store(tag: &str) -> SaveStore {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("eldmere-save-test-{tag}-{}-{nanos}", std::process::id()));
        SaveStore::at(dir)
    }

    #[test]
    fn round_trip_preserves_hero_gender_gear_bank_and_world() {
        let store = temp_store("roundtrip");
        let mut rng = StdRng::seed_from_u64(42);
        let mut hero = Hero::with_gender(Gender::Female, &mut rng);
        hero.gold = 123;
        hero.gain_xp(60);
        hero.hp = hero.max_hp - 5;
        hero.pack.add(Supply::Whetstone);
        hero.pack.add(Supply::Antidote);
        hero.poison = 4;
        hero.cooled = 15;
        hero.arena_best = 6;

        let mut world = World::new(&mut rng);
        // Walk a step, light Bramblewick's waystone, and beat a boss.
        world.step(Dir::Right, &mut rng);
        world.defeat_boss(Zone::Greenhollow);
        let stone = Zone::Bramblewick.waystone();
        world.hero = stone.step(Dir::Down);
        world.set_view(world.view());
        world.facing = Dir::Up;
        world.interact();

        let original = SaveData::capture(&hero, 9, 450, &world);
        store.save(1, &original).expect("save succeeds");

        let SlotState::Occupied(loaded) = store.load(1) else {
            panic!("expected occupied slot");
        };
        assert_eq!(*loaded, original);
        assert_eq!(loaded.hero.gender, Gender::Female);
        assert_eq!(loaded.bank, 450);
        assert_eq!(loaded.wins, 9);

        let restored = World::from_save(&loaded.world, &mut rng);
        assert_eq!(restored.zone, world.zone);
        assert_eq!(restored.hero, world.hero);
        assert_eq!(restored.facing, world.facing);
        assert!(restored.is_lit(Zone::Bramblewick));
        assert!(restored.boss_beaten(Zone::Greenhollow));
        assert_eq!(restored.explored(Zone::Bramblewick), world.explored(Zone::Bramblewick));

        let _ = fs::remove_dir_all(&store.dir);
    }

    #[test]
    fn empty_delete_and_corrupted_slots_are_handled_gracefully() {
        let store = temp_store("edgecases");
        let all = store.load_all();
        assert!(all.iter().all(|s| matches!(s, SlotState::Empty)));

        fs::create_dir_all(&store.dir).unwrap();
        fs::write(store.slot_path(0), "{ not valid json").unwrap();
        assert!(matches!(store.load(0), SlotState::Corrupted(_)));

        // Deleting a corrupted or empty slot works cleanly.
        store.delete(0).expect("delete corrupted");
        assert!(matches!(store.load(0), SlotState::Empty));
        store.delete(2).expect("delete empty");

        let _ = fs::remove_dir_all(&store.dir);
    }

    #[test]
    fn loaded_hero_hp_is_clamped_to_alive() {
        let store = temp_store("clamp");
        let mut rng = StdRng::seed_from_u64(7);
        let mut hero = Hero::with_gender(Gender::Male, &mut rng);
        hero.hp = 0;
        let world = World::new(&mut rng);
        let data = SaveData::capture(&hero, 0, 0, &world);
        store.save(0, &data).unwrap();

        let SlotState::Occupied(loaded) = store.load(0) else {
            panic!("expected occupied slot");
        };
        assert_eq!(loaded.hero.hp, 1);

        // Invalid hero position falls back safely to Bramblewick start.
        let mut bad_world = loaded.world.clone();
        bad_world.hero = Pos { x: 999, y: 999 };
        let restored = World::from_save(&bad_world, &mut rng);
        assert_eq!(restored.zone, Zone::Bramblewick);
        assert_eq!(restored.hero, World::start());

        let _ = fs::remove_dir_all(&store.dir);
    }
}
