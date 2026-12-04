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

    pub const ALL: [Rarity; 5] = [Rarity::Common, Rarity::Uncommon, Rarity::Rare, Rarity::Legendary, Rarity::Mythic];

    /// How likely each rarity is to drop in a zone of `danger`, relative to the others, from
    /// Common to Mythic. Loot gets better the deeper into Eldmere you go, roughly keeping pace
    /// with the gear the balance report assumes a hero has found by each zone's level.
    pub fn drop_weights(danger: u32) -> [f32; 5] {
        match danger {
            0..=3 => [70.0, 25.0, 5.0, 0.0, 0.0],
            4..=6 => [45.0, 40.0, 13.0, 2.0, 0.0],
            7..=10 => [20.0, 45.0, 30.0, 5.0, 0.0],
            11..=14 => [5.0, 30.0, 45.0, 18.0, 2.0],
            15..=16 => [0.0, 12.0, 43.0, 37.0, 8.0],
            _ => [0.0, 0.0, 30.0, 50.0, 20.0],
        }
    }

    /// A random rarity for a drop in a zone of `danger`.
    pub fn roll(danger: u32, rng: &mut impl Rng) -> Rarity {
        let weights = Rarity::drop_weights(danger);
        let mut roll = rng.random_range(0.0..weights.iter().sum::<f32>());
        for (rarity, weight) in Rarity::ALL.into_iter().zip(weights) {
            roll -= weight;
            if roll < 0.0 {
                return rarity;
            }
        }
        Rarity::Common // only reachable through float rounding
    }
}

// ============================================================================
// Quality
// ============================================================================

/// How well a piece of gear was made, on top of its rarity: two pieces of the same rarity can
/// differ by up to 30%. A weapon's quality scales its damage, and armor's its protection.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Quality {
    Crude,
    #[default]
    Standard,
    Fine,
    Masterwork,
}

impl Quality {
    pub const ALL: [Quality; 4] = [Quality::Crude, Quality::Standard, Quality::Fine, Quality::Masterwork];

    pub fn name(self) -> &'static str {
        match self {
            Quality::Crude => "Crude",
            Quality::Standard => "Standard",
            Quality::Fine => "Fine",
            Quality::Masterwork => "Masterwork",
        }
    }

    /// What it multiplies a weapon's damage or armor's protection by.
    pub fn multiplier(self) -> f32 {
        match self {
            Quality::Crude => 0.85,
            Quality::Standard => 1.0,
            Quality::Fine => 1.08,
            Quality::Masterwork => 1.15,
        }
    }

    /// How likely each quality is to drop, relative to the others.
    fn drop_weight(self) -> f32 {
        match self {
            Quality::Crude => 20.0,
            Quality::Standard => 50.0,
            Quality::Fine => 22.0,
            Quality::Masterwork => 8.0,
        }
    }

    /// A random quality for a drop.
    pub fn roll(rng: &mut impl Rng) -> Quality {
        let mut roll = rng.random_range(0.0..Quality::ALL.iter().map(|q| q.drop_weight()).sum::<f32>());
        for quality in Quality::ALL {
            roll -= quality.drop_weight();
            if roll < 0.0 {
                return quality;
            }
        }
        Quality::Standard // only reachable through float rounding
    }
}

/// Takes rarity words out of a name from the gear files. Their names sometimes claim one rarity
/// ("The Legendary Shortbow of ...") while the item is another, and a piece's rarity can change
/// at the forge anyway, so the name leaves it out: the rarity is shown beside it.
pub fn strip_rarity_words(name: &str) -> String {
    name.split(' ').filter(|word| !Rarity::ALL.iter().any(|rarity| rarity.name() == *word)).collect::<Vec<_>>().join(" ")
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
    /// Older saves have none, so their gear is Standard.
    #[serde(default)]
    pub quality: Quality,
}

impl Weapon {
    /// The JSON has no damage stat, so it comes from hands, rarity and quality.
    pub fn damage(&self) -> u32 {
        let hands = if self.hands >= 2 { 1.5 } else { 1.0 };
        (8.0 * hands * self.rarity.damage_multiplier() * self.quality.multiplier()).round() as u32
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
    /// Each point reduces incoming damage. Already includes its quality.
    pub protection: f32,
    pub rarity: Rarity,
    /// Older saves have none, so their gear is Standard.
    #[serde(default)]
    pub quality: Quality,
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

    pub fn quality(&self) -> Quality {
        match self {
            Item::Weapon(w) => w.quality,
            Item::Armor(a) | Item::Helmet(a) => a.quality,
        }
    }

    /// Its rarity, with its quality in front unless it's Standard: "Rare", "Masterwork Rare".
    pub fn grade(&self) -> String {
        match self.quality() {
            Quality::Standard => self.rarity().name().to_string(),
            quality => format!("{} {}", quality.name(), self.rarity().name()),
        }
    }

    /// The same piece made at `quality` instead of Standard. A weapon's damage takes its quality
    /// into account, and armor's protection is scaled here.
    fn made_at(self, quality: Quality) -> Item {
        let scale = quality.multiplier() / self.quality().multiplier();
        let remake = |a: Armor| Armor { protection: (a.protection * scale * 100.0).round() / 100.0, quality, ..a };
        match self {
            Item::Weapon(w) => Item::Weapon(Weapon { quality, ..w }),
            Item::Armor(a) => Item::Armor(remake(a)),
            Item::Helmet(a) => Item::Helmet(remake(a)),
        }
    }

    /// Takes rarity words out of the item's name (see [`strip_rarity_words`]).
    pub fn strip_rarity_words(&mut self) {
        match self {
            Item::Weapon(w) => w.name = strip_rarity_words(&w.name),
            Item::Armor(a) | Item::Helmet(a) => a.name = strip_rarity_words(&a.name),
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
        Some(self.at_rarity(self.rarity().next()?))
    }

    /// The same piece at `rarity`, higher or lower. Armor's stats are a base for its class times
    /// its rarity's tier, so they scale to match.
    pub fn at_rarity(&self, rarity: Rarity) -> Item {
        let rescale = |a: &Armor| {
            let scale = |stat: f32| (stat / a.rarity.tier() * rarity.tier() * 100.0).round() / 100.0;
            Armor { protection: scale(a.protection), movement: scale(a.movement), rarity, ..a.clone() }
        };
        match self {
            Item::Weapon(w) => Item::Weapon(Weapon { rarity, ..w.clone() }),
            Item::Armor(a) => Item::Armor(rescale(a)),
            Item::Helmet(a) => Item::Helmet(rescale(a)),
        }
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
        Armor {
            name: strip_rarity_words(&raw.name),
            class: raw.class,
            movement: raw.movement,
            protection: raw.protection,
            rarity: raw.rarity,
            quality: Quality::Standard,
        }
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
                    name: strip_rarity_words(&raw.name),
                    kind: raw.kind,
                    hands,
                    range: raw.attack_range,
                    attack_speed: raw.attack_speed,
                    rarity: raw.rarity,
                    quality: Quality::Standard,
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

    /// A random drop for a zone of `danger`: rolls a rarity for the zone, then a piece of gear.
    pub fn roll_loot(&self, danger: u32, rng: &mut impl Rng) -> Item {
        self.roll_loot_min_rarity(Rarity::Common, danger, rng)
    }

    /// A random drop for a zone of `danger`, at least `min` rarity (for treasure chests, Rare
    /// Elites and mini bosses).
    pub fn roll_loot_min_rarity(&self, min: Rarity, danger: u32, rng: &mut impl Rng) -> Item {
        self.item_of(Rarity::roll(danger, rng).max(min), rng)
    }

    /// A random piece of gear of `rarity`, of a random quality. The gear files don't have every rarity in every slot
    /// (every helmet in them is Rare, for one), so when a slot has none of that rarity, a piece
    /// of another rarity is reforged to it.
    pub fn item_of(&self, rarity: Rarity, rng: &mut impl Rng) -> Item {
        let item = match rng.random_range(0..10) {
            0..=3 => Item::Weapon(pick_of(&self.weapons, |w| w.rarity, rarity, rng).clone()),
            4..=6 => Item::Armor(pick_of(&self.armors, |a| a.rarity, rarity, rng).clone()),
            _ => Item::Helmet(pick_of(&self.helmets, |a| a.rarity, rarity, rng).clone()),
        };
        item.at_rarity(rarity).made_at(Quality::roll(rng))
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

/// A random one of `items` of `rarity`, or any of them if none are.
fn pick_of<'a, T>(items: &'a [T], rarity_of: impl Fn(&T) -> Rarity, rarity: Rarity, rng: &mut impl Rng) -> &'a T {
    let matching: Vec<&T> = items.iter().filter(|item| rarity_of(item) == rarity).collect();
    if matching.is_empty() {
        &items[rng.random_range(0..items.len())]
    } else {
        matching[rng.random_range(0..matching.len())]
    }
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
            quality: Quality::Standard,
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
            quality: Quality::Standard,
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
        let slots: Vec<Slot> = (0..500).map(|_| CATALOG.roll_loot(0, &mut rng).slot()).collect();
        for slot in [Slot::Weapon, Slot::Armor, Slot::Helmet] {
            assert!(slots.contains(&slot), "never rolled a {}", slot.name());
        }
    }

    #[test]
    fn min_rarity_loot_rolls_always_meet_the_floor() {
        let mut rng = rand::rng();
        for _ in 0..100 {
            assert!(CATALOG.roll_loot_min_rarity(Rarity::Rare, 0, &mut rng).rarity() >= Rarity::Rare);
            assert!(CATALOG.roll_loot_min_rarity(Rarity::Legendary, 0, &mut rng).rarity() >= Rarity::Legendary);
        }
    }

    #[test]
    fn every_rarity_drops_in_every_slot() {
        let mut rng = rand::rng();
        for rarity in Rarity::ALL {
            for _ in 0..30 {
                let item = CATALOG.item_of(rarity, &mut rng);
                assert_eq!(item.rarity(), rarity);
            }
        }
        // The gear files only have Rare helmets, but a Common one scales down to a Common's stats.
        let helmet = Armor {
            name: "Helm".into(),
            class: "medium".into(),
            movement: 3.0,
            protection: 3.0,
            rarity: Rarity::Rare,
            quality: Quality::Standard,
        };
        let Item::Helmet(common) = Item::Helmet(helmet).at_rarity(Rarity::Common) else { unreachable!() };
        assert_eq!((common.protection, common.movement), (1.0, 1.0));
    }

    #[test]
    fn deeper_zones_drop_better_loot() {
        let mut rng = rand::rng();
        let mut average = |danger| (0..2000).map(|_| Rarity::roll(danger, &mut rng) as u32).sum::<u32>() as f32 / 2000.0;
        let (meadow, marsh, crater) = (average(0), average(9), average(17));
        assert!(meadow < marsh && marsh < crater, "{meadow} {marsh} {crater}");
        assert!(Rarity::drop_weights(0)[4] == 0.0, "no Mythic drops in the first zones");
        assert!(Rarity::drop_weights(17)[0] == 0.0, "no Common drops in the crater");
    }

    #[test]
    fn quality_makes_gear_of_one_rarity_differ() {
        let sword = |quality| Weapon {
            name: "Test".into(),
            kind: "Sword".into(),
            hands: 1,
            range: 0.0,
            attack_speed: 1.0,
            rarity: Rarity::Rare,
            quality,
        };
        let damage: Vec<u32> = Quality::ALL.into_iter().map(|q| sword(q).damage()).collect();
        assert_eq!(damage, [10, 12, 13, 14]);

        let helmet = Armor {
            name: "Helm".into(),
            class: "medium".into(),
            movement: 3.0,
            protection: 3.0,
            rarity: Rarity::Rare,
            quality: Quality::Standard,
        };
        let Item::Helmet(fine) = Item::Helmet(helmet).made_at(Quality::Masterwork) else { unreachable!() };
        assert_eq!((fine.protection, fine.movement), (3.45, 3.0), "quality scales protection, not movement");

        // Tempering keeps the quality, and its bonus.
        let Some(Item::Helmet(tempered)) = Item::Helmet(fine).tempered() else { unreachable!() };
        assert_eq!((tempered.quality, tempered.protection), (Quality::Masterwork, 4.6));
        assert_eq!(Item::Helmet(tempered).grade(), "Masterwork Legendary");
    }

    #[test]
    fn drops_come_in_every_quality() {
        let mut rng = rand::rng();
        let found: Vec<Quality> = (0..500).map(|_| CATALOG.roll_loot(9, &mut rng).quality()).collect();
        for quality in Quality::ALL {
            assert!(found.contains(&quality), "never found a {} piece", quality.name());
        }
    }

    #[test]
    fn gear_names_never_claim_a_rarity() {
        assert_eq!(strip_rarity_words("The Legendary Shortbow of Morrik Blackthorn"), "The Shortbow of Morrik Blackthorn");
        assert_eq!(strip_rarity_words("The Savage Armor of Orin Deepwater"), "The Savage Armor of Orin Deepwater");
        let names = CATALOG.weapons.iter().map(|w| &w.name).chain(CATALOG.armors.iter().chain(&CATALOG.helmets).map(|a| &a.name));
        for name in names {
            assert_eq!(&strip_rarity_words(name), name);
        }
    }
}
