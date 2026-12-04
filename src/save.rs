//! Saving and loading adventures across multiple save slots.
//!
//! Each slot is stored as pretty-printed JSON in the user's application data directory. Writes go
//! to a temporary file first and are renamed into place so an interrupted write never corrupts an
//! existing save.

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::Duration;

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
    /// How long this adventure has been played, in whole seconds. Older saves start at zero.
    #[serde(default)]
    pub playtime_secs: u64,
    /// The playtime, in seconds, when The Crater's Heart fell, if it has.
    #[serde(default)]
    pub cleared_secs: Option<u64>,
    pub world: WorldSave,
}

impl SaveData {
    pub fn capture(hero: &Hero, wins: u32, bank: u32, playtime: Playtime, world: &World) -> Self {
        SaveData {
            version: SAVE_VERSION,
            hero: hero.clone(),
            wins,
            bank,
            playtime_secs: playtime.played.as_secs(),
            cleared_secs: playtime.cleared.map(|cleared| cleared.as_secs()),
            world: world.to_save(),
        }
    }

    pub fn playtime(&self) -> Playtime {
        Playtime { played: Duration::from_secs(self.playtime_secs), cleared: self.cleared_secs.map(Duration::from_secs) }
    }
}

/// How long an adventure has been played, and how long it took to beat the game.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Playtime {
    pub played: Duration,
    /// The playtime when The Crater's Heart fell, if it has.
    pub cleared: Option<Duration>,
}

impl Playtime {
    /// The longest gap between two clock ticks that still counts as play. Anything longer means
    /// the computer slept or the game stalled, and only this much of it is counted.
    pub const MAX_TICK: Duration = Duration::from_secs(1);

    /// Counts `elapsed` as play, up to [`Self::MAX_TICK`].
    pub fn add(&mut self, elapsed: Duration) {
        self.played += elapsed.min(Self::MAX_TICK);
    }

    /// Notes that the game was just beaten, unless it already had been.
    pub fn clear(&mut self) {
        self.cleared.get_or_insert(self.played);
    }
}

/// A playtime the way a player reads it: "45m", "3h 07m".
pub fn format_playtime(time: Duration) -> String {
    let minutes = time.as_secs() / 60;
    match minutes / 60 {
        0 => format!("{minutes}m"),
        hours => format!("{hours}h {:02}m", minutes % 60),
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
        // Gear saved before rarity words came out of gear names.
        for item in &mut data.hero.bag {
            item.strip_rarity_words();
        }
        for name in data
            .hero
            .weapon
            .iter_mut()
            .map(|w| &mut w.name)
            .chain(data.hero.armor.iter_mut().chain(&mut data.hero.helmet).map(|a| &mut a.name))
        {
            *name = crate::gear::strip_rarity_words(name);
        }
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

        let playtime = Playtime { played: Duration::from_secs(3 * 3600 + 7 * 60 + 5), cleared: Some(Duration::from_secs(9000)) };
        let original = SaveData::capture(&hero, 9, 450, playtime, &world);
        store.save(1, &original).expect("save succeeds");

        let SlotState::Occupied(loaded) = store.load(1) else {
            panic!("expected occupied slot");
        };
        assert_eq!(*loaded, original);
        assert_eq!(loaded.hero.gender, Gender::Female);
        assert_eq!(loaded.bank, 450);
        assert_eq!(loaded.wins, 9);
        assert_eq!(loaded.playtime(), playtime);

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
        let data = SaveData::capture(&hero, 0, 0, Playtime::default(), &world);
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

    #[test]
    fn saves_from_before_the_playtime_counter_load_with_none_played() {
        let store = temp_store("old-playtime");
        let mut rng = StdRng::seed_from_u64(3);
        let data = SaveData::capture(&Hero::new(&mut rng), 0, 0, Playtime::default(), &World::new(&mut rng));
        let mut json = serde_json::to_value(&data).unwrap();
        let fields = json.as_object_mut().unwrap();
        fields.remove("playtime_secs");
        fields.remove("cleared_secs");
        fs::create_dir_all(&store.dir).unwrap();
        fs::write(store.slot_path(0), json.to_string()).unwrap();

        let SlotState::Occupied(loaded) = store.load(0) else {
            panic!("expected occupied slot");
        };
        assert_eq!(loaded.playtime(), Playtime::default());

        let _ = fs::remove_dir_all(&store.dir);
    }

    #[test]
    fn playtime_counts_ticks_but_not_long_stalls_and_clears_only_once() {
        let mut playtime = Playtime::default();
        playtime.add(Duration::from_millis(33));
        playtime.add(Duration::from_secs(600));
        assert_eq!(playtime.played, Duration::from_millis(33) + Playtime::MAX_TICK);

        playtime.clear();
        let cleared = playtime.played;
        playtime.add(Duration::from_millis(500));
        playtime.clear();
        assert_eq!(playtime.cleared, Some(cleared));
    }

    #[test]
    fn playtime_reads_in_hours_and_minutes() {
        assert_eq!(format_playtime(Duration::from_secs(59)), "0m");
        assert_eq!(format_playtime(Duration::from_secs(45 * 60)), "45m");
        assert_eq!(format_playtime(Duration::from_secs(3 * 3600 + 7 * 60 + 59)), "3h 07m");
    }
}
