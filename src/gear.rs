//! Loot from the GearGenerator project.
//!
//! The JSON files in `assets/gear/` are copied from GearGenerator's `GeneratedWeapons/` output
//! and built straight into the game binary with `include_str!`.

use crate::status::Effect;
use std::sync::LazyLock;

use rand::Rng;
use serde::{Deserialize, Serialize};

const WEAPONS_JSON: &str = include_str!("../assets/gear/Weapons.json");
const ARMORS_JSON: &str = include_str!("../assets/gear/Armors.json");
const HELMETS_JSON: &str = include_str!("../assets/gear/Helmets.json");

/// Every piece of gear the game knows about, parsed once on first use.
pub static CATALOG: LazyLock<Catalog> = LazyLock::new(|| Catalog::from_json().expect("gear JSON in assets/gear is invalid"));

// ============================================================================
// Rarity
// ============================================================================

/// Variant names match the `"rarity"` strings in the JSON exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Rarity {
    Common,
    Uncommon,
    Rare,
    Legendary,
    Mythic,
}

impl Rarity {
    pub fn name(self) -> &'static str {
        match self {
            Rarity::Common => "Common",
            Rarity::Uncommon => "Uncommon",
            Rarity::Rare => "Rare",
            Rarity::Legendary => "Legendary",
            Rarity::Mythic => "Mythic",
        }
    }

    /// Weapon damage multiplier. (Armor stats come straight from the JSON instead.)
    pub fn damage_multiplier(self) -> f32 {
        match self {
            Rarity::Common => 1.0,
            Rarity::Uncommon => 1.25,
            Rarity::Rare => 1.5,
            Rarity::Legendary => 2.0,
            Rarity::Mythic => 2.5,
        }
    }

    /// One step rarer, or `None` for Mythic, the rarest there is.
    pub fn next(self) -> Option<Rarity> {
        match self {
            Rarity::Common => Some(Rarity::Uncommon),
            Rarity::Uncommon => Some(Rarity::Rare),
            Rarity::Rare => Some(Rarity::Legendary),
            Rarity::Legendary => Some(Rarity::Mythic),
            Rarity::Mythic => None,
        }
    }

    /// 1 for Common up to 5 for Mythic. Armor stats in the gear files are a base for each class
    /// (light, medium, heavy) times this.
    fn tier(self) -> f32 {
        self as u8 as f32 + 1.0
    }

    /// How likely an item of this rarity is to drop, relative to the others.
    pub fn drop_weight(self) -> f32 {
        match self {
            Rarity::Common => 10.0,
            Rarity::Uncommon => 6.0,
            Rarity::Rare => 3.0,
            Rarity::Legendary => 1.5,
            Rarity::Mythic => 1.0,
        }
    }
}

// ============================================================================
// Items
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Weapon {
    pub name: String,
    /// Sword, Dagger, Longbow, ...
    pub kind: String,
    pub hands: u8,
    /// 0 for melee weapons. Ranged weapons get a free shot at the start of each battle.
    pub range: f32,
    pub attack_speed: f32,
    pub rarity: Rarity,
}

impl Weapon {
    /// The JSON has no damage stat, so it comes from hands and rarity.
    pub fn damage(&self) -> u32 {
        let hands = if self.hands >= 2 { 1.5 } else { 1.0 };
        (8.0 * hands * self.rarity.damage_multiplier()).round() as u32
    }

    pub fn is_ranged(&self) -> bool {
        self.range > 0.0
    }

    pub fn summary(&self) -> String {
        let mut s = format!("{} · {}-handed · DMG {} · Speed {}", self.kind, self.hands, self.damage(), self.attack_speed);
        if self.is_ranged() {
            s += &format!(" · Range {}", self.range);
        }
        if let Some((effect, chance)) = Effect::for_weapon(&self.kind) {
            s += &format!(" · {:.0}% {}", chance * 100.0, effect.name());
        }
        s
    }
}

/// Body armor and helmets share the same stats.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Armor {
    pub name: String,
    /// light, medium, or heavy
    pub class: String,
    /// Each point adds dodge chance.
    pub movement: f32,
    /// Each point reduces incoming damage.
    pub protection: f32,
    pub rarity: Rarity,
}

impl Armor {
    pub fn summary(&self) -> String {
        format!("{} · Protection {} · Movement {}", capitalize(&self.class), self.protection, self.movement)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Weapon,
    Armor,
    Helmet,
}

impl Slot {
    pub fn name(self) -> &'static str {
        match self {
            Slot::Weapon => "Weapon",
            Slot::Armor => "Armor",
            Slot::Helmet => "Helmet",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Item {
    Weapon(Weapon),
    Armor(Armor),
    Helmet(Armor),
}

impl Item {
    pub fn name(&self) -> &str {
        match self {
            Item::Weapon(w) => &w.name,
            Item::Armor(a) | Item::Helmet(a) => &a.name,
        }
    }

    pub fn rarity(&self) -> Rarity {
        match self {
            Item::Weapon(w) => w.rarity,
            Item::Armor(a) | Item::Helmet(a) => a.rarity,
        }
    }

    pub fn slot(&self) -> Slot {
        match self {
            Item::Weapon(_) => Slot::Weapon,
            Item::Armor(_) => Slot::Armor,
            Item::Helmet(_) => Slot::Helmet,
        }
    }

    pub fn summary(&self) -> String {
        match self {
            Item::Weapon(w) => w.summary(),
            Item::Armor(a) | Item::Helmet(a) => a.summary(),
        }
    }

    /// The same piece, reforged one rarity higher, or `None` if it's already Mythic. A weapon's
    /// damage comes from its rarity, so it hits harder; armor's stats grow the way they do
    /// between rarities in the gear files.
    pub fn tempered(&self) -> Option<Item> {
        let next = self.rarity().next()?;
        let temper_armor = |a: &Armor| {
            let grow = next.tier() / a.rarity.tier();
            Armor { protection: a.protection * grow, movement: a.movement * grow, rarity: next, ..a.clone() }
        };
        Some(match self {
            Item::Weapon(w) => Item::Weapon(Weapon { rarity: next, ..w.clone() }),
            Item::Armor(a) => Item::Armor(temper_armor(a)),
            Item::Helmet(a) => Item::Helmet(temper_armor(a)),
        })
    }
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

// ============================================================================
// Loading the JSON
// ============================================================================

/// One weapon exactly as GearGenerator writes it.
#[derive(Deserialize)]
struct RawWeapon {
    name: String,
    #[serde(rename = "typeof")]
    kind: String,
    hands: String, // stored as a string, e.g. "2"
    attack_range: f32,
    attack_speed: f32,
    rarity: Rarity,
}

/// One armor or helmet exactly as GearGenerator writes it.
#[derive(Deserialize)]
struct RawArmor {
    name: String,
    #[serde(rename = "typeof")]
    class: String,
    movement: f32,
    protection: f32,
    rarity: Rarity,
}

impl From<RawArmor> for Armor {
    fn from(raw: RawArmor) -> Self {
        Armor { name: raw.name, class: raw.class, movement: raw.movement, protection: raw.protection, rarity: raw.rarity }
    }
}

pub struct Catalog {
    pub weapons: Vec<Weapon>,
    pub armors: Vec<Armor>,
    pub helmets: Vec<Armor>,
}

impl Catalog {
    fn from_json() -> Result<Self, String> {
        let raw_weapons: Vec<RawWeapon> = serde_json::from_str(WEAPONS_JSON).map_err(|e| format!("Weapons.json: {e}"))?;
        let raw_armors: Vec<RawArmor> = serde_json::from_str(ARMORS_JSON).map_err(|e| format!("Armors.json: {e}"))?;
        let raw_helmets: Vec<RawArmor> = serde_json::from_str(HELMETS_JSON).map_err(|e| format!("Helmets.json: {e}"))?;

        let weapons = raw_weapons
            .into_iter()
            .map(|raw| {
                let hands = raw.hands.trim().parse().map_err(|_| format!("{}: bad hands value {:?}", raw.name, raw.hands))?;
                Ok(Weapon {
                    name: raw.name,
                    kind: raw.kind,
                    hands,
                    range: raw.attack_range,
                    attack_speed: raw.attack_speed,
                    rarity: raw.rarity,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;

        let catalog = Catalog {
            weapons,
            armors: raw_armors.into_iter().map(Armor::from).collect(),
            helmets: raw_helmets.into_iter().map(Armor::from).collect(),
        };

        if catalog.weapons.is_empty() || catalog.armors.is_empty() || catalog.helmets.is_empty() {
            return Err("each gear file needs at least one item".to_string());
        }
        Ok(catalog)
    }

    /// A random drop: picks a slot, then an item weighted by rarity (rarer = less likely).
    pub fn roll_loot(&self, rng: &mut impl Rng) -> Item {
        match rng.random_range(0..10) {
            0..=3 => Item::Weapon(pick_weighted(&self.weapons, |w| w.rarity, rng).clone()),
            4..=6 => Item::Armor(pick_weighted(&self.armors, |a| a.rarity, rng).clone()),
            _ => Item::Helmet(pick_weighted(&self.helmets, |a| a.rarity, rng).clone()),
        }
    }

    /// A random drop guaranteed to be at least `min` rarity (used for treasure chests and Rare Elites).
    /// If a slot has no catalog items at or above `min`, tempers a rolled item up to `min`.
    pub fn roll_loot_min_rarity(&self, min: Rarity, rng: &mut impl Rng) -> Item {
        let mut item = match rng.random_range(0..10) {
            0..=3 => {
                let pool: Vec<&Weapon> = self.weapons.iter().filter(|w| w.rarity >= min).collect();
                if pool.is_empty() {
                    self.roll_loot(rng)
                } else {
                    Item::Weapon((*pick_weighted(&pool, |w| w.rarity, rng)).clone())
                }
            }
            4..=6 => {
                let pool: Vec<&Armor> = self.armors.iter().filter(|a| a.rarity >= min).collect();
                if pool.is_empty() {
                    self.roll_loot(rng)
                } else {
                    Item::Armor((*pick_weighted(&pool, |a| a.rarity, rng)).clone())
                }
            }
            _ => {
                let pool: Vec<&Armor> = self.helmets.iter().filter(|a| a.rarity >= min).collect();
                if pool.is_empty() {
                    self.roll_loot(rng)
                } else {
                    Item::Helmet((*pick_weighted(&pool, |a| a.rarity, rng)).clone())
                }
            }
        };
        while item.rarity() < min {
            match item.tempered() {
                Some(better) => item = better,
                None => break,
            }
        }
        item
    }

    /// A random Common weapon and Common armor to start a new hero with.
    pub fn starter_kit(&self, rng: &mut impl Rng) -> (Option<Weapon>, Option<Armor>) {
        let weapons: Vec<&Weapon> = self.weapons.iter().filter(|w| w.rarity == Rarity::Common).collect();
        let armors: Vec<&Armor> = self.armors.iter().filter(|a| a.rarity == Rarity::Common).collect();
        (pick_random(&weapons, rng).cloned(), pick_random(&armors, rng).cloned())
    }
}

fn pick_random<'a, T>(items: &[&'a T], rng: &mut impl Rng) -> Option<&'a T> {
    if items.is_empty() {
        None
    } else {
        Some(items[rng.random_range(0..items.len())])
    }
}

fn pick_weighted<'a, T>(items: &'a [T], rarity: impl Fn(&T) -> Rarity, rng: &mut impl Rng) -> &'a T {
    let total: f32 = items.iter().map(|item| rarity(item).drop_weight()).sum();
    let mut roll = rng.random_range(0.0..total);
    for item in items {
        roll -= rarity(item).drop_weight();
        if roll < 0.0 {
            return item;
        }
    }
    &items[items.len() - 1] // only reachable through float rounding
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gear_files_parse() {
        assert!(!CATALOG.weapons.is_empty());
        assert!(!CATALOG.armors.is_empty());
        assert!(!CATALOG.helmets.is_empty());
    }

    #[test]
    fn two_handed_weapons_hit_harder() {
        let weapon = |hands| Weapon {
            name: "Test".into(),
            kind: "Sword".into(),
            hands,
            range: 0.0,
            attack_speed: 1.0,
            rarity: Rarity::Common,
        };
        assert!(weapon(2).damage() > weapon(1).damage());
    }

    #[test]
    fn tempering_climbs_one_rarity_at_a_time_and_stops_at_mythic() {
        let mut item = Item::Weapon(Weapon {
            name: "Test".into(),
            kind: "Sword".into(),
            hands: 1,
            range: 0.0,
            attack_speed: 1.0,
            rarity: Rarity::Common,
        });
        let mut damage = 0;
        for rarity in [Rarity::Uncommon, Rarity::Rare, Rarity::Legendary, Rarity::Mythic] {
            item = item.tempered().expect("not Mythic yet");
            assert_eq!(item.rarity(), rarity);
            let Item::Weapon(w) = &item else { panic!("still a weapon") };
            assert!(w.damage() > damage, "tempering to {} should add damage", rarity.name());
            damage = w.damage();
        }
        assert_eq!(item.tempered(), None);
    }

    #[test]
    fn tempered_armor_matches_armor_found_at_that_rarity() {
        // A Common medium armor tempered up to Rare should be as good as a Rare medium helmet
        // from the gear files (body armor and helmets share stats).
        let common = CATALOG.armors.iter().find(|a| a.rarity == Rarity::Common && a.class == "medium").expect("a Common medium armor");
        let rare = CATALOG.helmets.iter().find(|a| a.rarity == Rarity::Rare && a.class == "medium").expect("a Rare medium helmet");
        let tempered = Item::Armor(common.clone()).tempered().and_then(|item| item.tempered());
        let Some(Item::Armor(tempered)) = tempered else { panic!("tempering keeps armor as armor") };
        assert_eq!(tempered.rarity, Rarity::Rare);
        assert_eq!((tempered.protection, tempered.movement), (rare.protection, rare.movement));
        assert_eq!(tempered.name, common.name);
    }

    #[test]
    fn loot_rolls_cover_every_slot() {
        let mut rng = rand::rng();
        let slots: Vec<Slot> = (0..500).map(|_| CATALOG.roll_loot(&mut rng).slot()).collect();
        for slot in [Slot::Weapon, Slot::Armor, Slot::Helmet] {
            assert!(slots.contains(&slot), "never rolled a {}", slot.name());
        }
    }

    #[test]
    fn min_rarity_loot_rolls_always_meet_the_floor() {
        let mut rng = rand::rng();
        for _ in 0..100 {
            assert!(CATALOG.roll_loot_min_rarity(Rarity::Rare, &mut rng).rarity() >= Rarity::Rare);
            assert!(CATALOG.roll_loot_min_rarity(Rarity::Legendary, &mut rng).rarity() >= Rarity::Legendary);
        }
    }
}
