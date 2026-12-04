use std::collections::BTreeMap;

use rand::Rng;
use serde::{Deserialize, Serialize};

use crate::gear::{Armor, Item, Slot, Weapon, CATALOG};
use crate::monster::Monster;
use crate::shop::{sell_price, temper_price, Pack, Supply, SALVE_PRICE, SALVE_STEPS};

const BASE_HP: u32 = 60;
const BASE_STRENGTH: u32 = 4;
const BASE_SPEED: u32 = 8;
const MAX_DODGE: f32 = 0.30;

/// Gained every level up.
pub const HP_PER_LEVEL: u32 = 8;
pub const STRENGTH_PER_LEVEL: u32 = 2;
/// Fraction of max HP the heat of the Ashen Wastes burns away with each step across open ash.
pub const HEAT_BURN: f32 = 0.02;

/// How long a scorpion's venom lasts: battle turns and steps on the map both count.
pub const POISON_LENGTH: u32 = 12;
/// Fraction of max HP poison takes each battle turn, and each step on the map.
pub const POISON_BATTLE: f32 = 0.04;
pub const POISON_STEP: f32 = 0.02;

/// How many battles a shrine's blessing lasts.
pub const BLESSING_BATTLES: u32 = 3;

/// Temporary boon granted by a shrine out in the wilds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Blessing {
    /// Restores full HP immediately, cures poison, and heals 10% max HP after each won battle.
    Mending,
    /// +25% crit chance and +15% attack damage in battle.
    Keenness,
    /// -20% damage taken and start each battle Braced.
    Ward,
    /// +5 speed and start each battle with +1 stamina.
    Wind,
}

impl Blessing {
    pub fn name(self) -> &'static str {
        match self {
            Blessing::Mending => "Shrine of Mending",
            Blessing::Keenness => "Shrine of Keenness",
            Blessing::Ward => "Shrine of Ward",
            Blessing::Wind => "Shrine of Wind",
        }
    }

    pub fn short_name(self) -> &'static str {
        match self {
            Blessing::Mending => "Mending",
            Blessing::Keenness => "Keenness",
            Blessing::Ward => "Ward",
            Blessing::Wind => "Wind",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Blessing::Mending => "Full heal now, and restore 10% HP after each win",
            Blessing::Keenness => "+15% attack and +25% crit chance",
            Blessing::Ward => "-20% damage taken and start fights Braced",
            Blessing::Wind => "+5 speed and +1 starting stamina",
        }
    }
}

/// Where a piece of the hero's gear is: worn, or in the bag at an index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GearSpot {
    Worn(Slot),
    Bag(usize),
}

/// XP needed to go from `level` to `level + 1`.
pub fn xp_to_next_level(level: u32) -> u32 {
    20 * level + 5 * level * level
}

/// Combat numbers worked out from whatever gear is equipped.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stats {
    pub attack: u32,
    pub speed: u32,
    pub protection: f32,
    /// 0.0 to 1.0
    pub dodge: f32,
}

impl Stats {
    pub fn from_gear(strength: u32, weapon: Option<&Weapon>, armor: Option<&Armor>, helmet: Option<&Armor>) -> Self {
        let movement = armor.map_or(0.0, |a| a.movement) + helmet.map_or(0.0, |h| h.movement);
        Stats {
            attack: strength + weapon.map_or(0, |w| w.damage()),
            speed: BASE_SPEED + weapon.map_or(0, |w| (w.attack_speed * 2.0).round() as u32),
            protection: armor.map_or(0.0, |a| a.protection) + helmet.map_or(0.0, |h| h.protection),
            dodge: (movement * 0.02).min(MAX_DODGE),
        }
    }

    /// Fraction of incoming damage that gets through armor.
    pub fn damage_taken_multiplier(&self) -> f32 {
        mitigation(self.protection)
    }
}

/// Shared by heroes and monsters: each point of protection blocks a bit more damage.
pub fn mitigation(protection: f32) -> f32 {
    100.0 / (100.0 + protection * 8.0)
}

/// Whether the hero is male or female, chosen when starting a new game.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gender {
    #[default]
    Male,
    Female,
}

impl Gender {
    pub const ALL: [Gender; 2] = [Gender::Male, Gender::Female];

    pub fn name(self) -> &'static str {
        match self {
            Gender::Male => "Male",
            Gender::Female => "Female",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hero {
    #[serde(default)]
    pub gender: Gender,
    pub level: u32,
    /// XP earned toward the next level.
    pub xp: u32,
    pub max_hp: u32,
    pub hp: u32,
    pub weapon: Option<Weapon>,
    pub armor: Option<Armor>,
    pub helmet: Option<Armor>,
    pub bag: Vec<Item>,
    pub gold: u32,
    /// Supplies bought in town, carried into every battle until used.
    pub pack: Pack,
    /// Turns or steps of poison left.
    #[serde(default)]
    pub poison: u32,
    /// Steps across ash left before Emberhold's cooling salve wears off.
    #[serde(default)]
    pub cooled: u32,
    /// The most waves of the Pit this hero has beaten in one go.
    #[serde(default)]
    pub arena_best: u32,
    /// Active shrine blessing and how many battles remain on it.
    #[serde(default)]
    pub blessing: Option<(Blessing, u32)>,
    /// How many of each monster the hero has beaten, for the Roost Library's bestiary. Ordinary
    /// monsters are counted by kind; bosses by name.
    #[serde(default)]
    pub bestiary: BTreeMap<String, u32>,
}

impl Hero {
    pub fn new(rng: &mut impl Rng) -> Self {
        Self::with_gender(Gender::Male, rng)
    }

    pub fn with_gender(gender: Gender, rng: &mut impl Rng) -> Self {
        let (weapon, armor) = CATALOG.starter_kit(rng);
        Hero {
            gender,
            level: 1,
            xp: 0,
            max_hp: BASE_HP,
            hp: BASE_HP,
            weapon,
            armor,
            helmet: None,
            bag: Vec::new(),
            gold: 0,
            pack: Pack::default(),
            poison: 0,
            cooled: 0,
            arena_best: 0,
            blessing: None,
            bestiary: BTreeMap::new(),
        }
    }

    /// Notes a beaten monster in the bestiary. Returns true if it's the first of its kind.
    pub fn record_defeat(&mut self, monster: &Monster) -> bool {
        let count = self.bestiary.entry(Hero::bestiary_key(monster).to_string()).or_default();
        *count += 1;
        *count == 1
    }

    /// How many of `key` (a kind of monster, or a boss's name) the hero has beaten.
    pub fn defeats(&self, key: &str) -> u32 {
        self.bestiary.get(key).copied().unwrap_or(0)
    }

    /// The bestiary counts ordinary monsters (elites included) by kind, and bosses by name.
    fn bestiary_key(monster: &Monster) -> &str {
        if monster.boss || monster.phase > 0 {
            &monster.name
        } else {
            monster.species
        }
    }

    /// The currently active shrine blessing, if any battles remain on it.
    pub fn active_blessing(&self) -> Option<Blessing> {
        self.blessing.and_then(|(b, left)| (left > 0).then_some(b))
    }

    /// Grants `blessing` for [`BLESSING_BATTLES`] battles. Mending also heals and cures poison at once.
    pub fn grant_blessing(&mut self, blessing: Blessing) {
        if blessing == Blessing::Mending {
            self.hp = self.max_hp;
            self.poison = 0;
        }
        self.blessing = Some((blessing, BLESSING_BATTLES));
    }

    /// Uses one battle charge of the active shrine blessing, clearing it when spent.
    pub fn tick_blessing(&mut self) {
        if let Some((b, left)) = self.blessing {
            self.blessing = (left > 1).then_some((b, left - 1));
        }
    }

    pub fn strength(&self) -> u32 {
        BASE_STRENGTH + STRENGTH_PER_LEVEL * (self.level - 1)
    }

    pub fn stats(&self) -> Stats {
        let mut stats = Stats::from_gear(self.strength(), self.weapon.as_ref(), self.armor.as_ref(), self.helmet.as_ref());
        if self.active_blessing() == Some(Blessing::Wind) {
            stats.speed += 5;
        }
        stats
    }

    pub fn xp_to_next_level(&self) -> u32 {
        xp_to_next_level(self.level)
    }

    /// Adds XP, leveling up as many times as it covers. Returns the new levels reached.
    pub fn gain_xp(&mut self, amount: u32) -> Vec<u32> {
        self.xp += amount;
        let mut new_levels = Vec::new();
        while self.xp >= self.xp_to_next_level() {
            self.xp -= self.xp_to_next_level();
            self.level += 1;
            self.max_hp += HP_PER_LEVEL;
            self.hp = self.max_hp;
            new_levels.push(self.level);
        }
        new_levels
    }

    /// What the hero's stats would be with `item` equipped instead of the current one.
    pub fn stats_if_equipped(&self, item: &Item) -> Stats {
        match item {
            Item::Weapon(w) => Stats::from_gear(self.strength(), Some(w), self.armor.as_ref(), self.helmet.as_ref()),
            Item::Armor(a) => Stats::from_gear(self.strength(), self.weapon.as_ref(), Some(a), self.helmet.as_ref()),
            Item::Helmet(h) => Stats::from_gear(self.strength(), self.weapon.as_ref(), self.armor.as_ref(), Some(h)),
        }
    }

    pub fn equipped(&self, slot: Slot) -> Option<Item> {
        match slot {
            Slot::Weapon => self.weapon.clone().map(Item::Weapon),
            Slot::Armor => self.armor.clone().map(Item::Armor),
            Slot::Helmet => self.helmet.clone().map(Item::Helmet),
        }
    }

    /// Equips the bag item at `index`. Whatever was in that slot goes back into the bag.
    pub fn equip_from_bag(&mut self, index: usize) {
        if index >= self.bag.len() {
            return;
        }
        let previous = match self.bag.remove(index) {
            Item::Weapon(w) => self.weapon.replace(w).map(Item::Weapon),
            Item::Armor(a) => self.armor.replace(a).map(Item::Armor),
            Item::Helmet(h) => self.helmet.replace(h).map(Item::Helmet),
        };
        if let Some(item) = previous {
            self.bag.insert(index, item);
        }
    }

    pub fn unequip(&mut self, slot: Slot) {
        let removed = match slot {
            Slot::Weapon => self.weapon.take().map(Item::Weapon),
            Slot::Armor => self.armor.take().map(Item::Armor),
            Slot::Helmet => self.helmet.take().map(Item::Helmet),
        };
        self.bag.extend(removed);
    }

    /// Sells the bag item at `index`. Returns the gold earned.
    pub fn sell_from_bag(&mut self, index: usize) -> u32 {
        if index >= self.bag.len() {
            return 0;
        }
        let price = sell_price(&self.bag.remove(index));
        self.gold += price;
        price
    }

    pub fn gear_at(&self, spot: GearSpot) -> Option<Item> {
        match spot {
            GearSpot::Worn(slot) => self.equipped(slot),
            GearSpot::Bag(index) => self.bag.get(index).cloned(),
        }
    }

    /// Whether the forge can temper the gear at `spot`: it's there, it isn't Mythic yet, and the
    /// hero can afford it.
    pub fn can_temper(&self, spot: GearSpot) -> bool {
        self.gear_at(spot).and_then(|item| temper_price(&item)).is_some_and(|price| self.gold >= price)
    }

    /// Pays the forge to temper the gear at `spot` one rarity higher, right where it is. Returns
    /// whether it happened.
    pub fn temper(&mut self, spot: GearSpot) -> bool {
        if !self.can_temper(spot) {
            return false;
        }
        let item = self.gear_at(spot).expect("can_temper checked it's there");
        let (Some(price), Some(better)) = (temper_price(&item), item.tempered()) else {
            return false;
        };
        self.gold -= price;
        match (spot, better) {
            (GearSpot::Bag(index), better) => self.bag[index] = better,
            (GearSpot::Worn(_), Item::Weapon(w)) => self.weapon = Some(w),
            (GearSpot::Worn(_), Item::Armor(a)) => self.armor = Some(a),
            (GearSpot::Worn(_), Item::Helmet(h)) => self.helmet = Some(h),
        }
        true
    }

    pub fn can_buy(&self, supply: Supply) -> bool {
        self.gold >= supply.price() && self.pack.has_room_for(supply)
    }

    /// Buys `supply` into the pack if there's gold and room for it.
    pub fn buy(&mut self, supply: Supply) {
        if self.can_buy(supply) {
            self.gold -= supply.price();
            self.pack.add(supply);
        }
    }

    pub fn is_defeated(&self) -> bool {
        self.hp == 0
    }

    pub fn take_damage(&mut self, amount: u32) {
        self.hp = self.hp.saturating_sub(amount);
    }

    /// Burns away a little HP for a step across scorching ash. The heat wears you down but never
    /// finishes you off: it stops at 1 HP. Returns how much was lost.
    pub fn scorch(&mut self) -> u32 {
        if self.cooled > 0 {
            self.cooled -= 1;
            return 0;
        }
        let burn = ((self.max_hp as f32 * HEAT_BURN).round() as u32).max(1);
        let lost = burn.min(self.hp.saturating_sub(1));
        self.hp -= lost;
        lost
    }

    /// A night at an inn: full HP, and any poison drawn out.
    pub fn rest(&mut self) {
        self.hp = self.max_hp;
        self.poison = 0;
    }

    /// Poison wears on: loses `fraction` of max HP (never the last point) and a turn or step of
    /// poison. Returns the HP lost.
    pub fn poison_tick(&mut self, fraction: f32) -> u32 {
        if self.poison == 0 {
            return 0;
        }
        self.poison -= 1;
        let sting = ((self.max_hp as f32 * fraction).round() as u32).max(1);
        let lost = sting.min(self.hp.saturating_sub(1));
        self.hp -= lost;
        lost
    }

    pub fn can_buy_salve(&self) -> bool {
        self.gold >= SALVE_PRICE
    }

    /// Buys and rubs on a cooling salve: the ash can't burn the hero for a while.
    pub fn buy_salve(&mut self) {
        if self.can_buy_salve() {
            self.gold -= SALVE_PRICE;
            self.cooled = SALVE_STEPS;
        }
    }

    /// Heals up to `amount`, never above max HP. Returns how much was actually restored.
    pub fn heal(&mut self, amount: u32) -> u32 {
        let before = self.hp;
        self.hp = (self.hp + amount).min(self.max_hp);
        self.hp - before
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gear::{Quality, Rarity};

    #[test]
    fn the_bestiary_counts_kinds_and_bosses_apart() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        assert!(hero.record_defeat(&Monster::spawn(&["Goblin"], 0, &mut rng)), "the first goblin is news");
        assert!(!hero.record_defeat(&Monster::spawn_elite(&["Goblin"], 0, &mut rng)));
        hero.record_defeat(&Monster::spawn_boss("Goblin", "Goblin Chieftain", 0, (3.0, 1.25), &mut rng));
        assert_eq!(hero.defeats("Goblin"), 2, "an elite still counts as its kind");
        assert_eq!(hero.defeats("Goblin Chieftain"), 1);
        assert_eq!(hero.defeats("Skeleton"), 0);
    }

    #[test]
    fn tempering_costs_gold_and_upgrades_gear_where_it_is() {
        let mut hero = Hero::new(&mut rand::rng());
        let weapon = hero.weapon.clone().expect("heroes start with a weapon");
        assert_eq!(weapon.rarity, Rarity::Common);
        let attack = hero.stats().attack;

        hero.gold = 39;
        assert!(!hero.can_temper(GearSpot::Worn(Slot::Weapon)), "40g to temper to Uncommon");
        assert!(!hero.temper(GearSpot::Worn(Slot::Weapon)));
        hero.gold = 50;
        assert!(hero.temper(GearSpot::Worn(Slot::Weapon)));
        assert_eq!(hero.gold, 10);
        assert_eq!(hero.weapon.as_ref().map(|w| w.rarity), Some(Rarity::Uncommon));
        assert!(hero.stats().attack > attack);

        // Gear in the bag is tempered in place.
        hero.bag.push(Item::Weapon(weapon));
        hero.gold = 40;
        assert!(hero.temper(GearSpot::Bag(0)));
        assert_eq!(hero.bag[0].rarity(), Rarity::Uncommon);

        // Nothing to temper in an empty slot or past the end of the bag.
        hero.gold = 1000;
        hero.helmet = None;
        assert!(!hero.can_temper(GearSpot::Worn(Slot::Helmet)));
        assert!(!hero.can_temper(GearSpot::Bag(5)));
    }

    #[test]
    fn cooling_salve_keeps_the_heat_off_for_a_while() {
        let mut hero = Hero::new(&mut rand::rng());
        hero.max_hp = 200;
        hero.hp = 200;
        hero.gold = SALVE_PRICE;
        hero.buy_salve();
        assert_eq!((hero.gold, hero.cooled), (0, SALVE_STEPS));
        for _ in 0..SALVE_STEPS {
            assert_eq!(hero.scorch(), 0);
        }
        assert_eq!(hero.hp, 200);
        assert_eq!(hero.scorch(), 4, "the salve has worn off");
    }

    #[test]
    fn poison_wears_off_never_kills_and_an_inn_cures_it() {
        let mut hero = Hero::new(&mut rand::rng());
        hero.max_hp = 100;
        hero.hp = 100;
        hero.poison = POISON_LENGTH;
        assert_eq!(hero.poison_tick(POISON_STEP), 2);
        assert_eq!(hero.poison, POISON_LENGTH - 1);
        hero.hp = 1;
        assert_eq!(hero.poison_tick(POISON_STEP), 0, "poison never takes the last point");
        hero.rest();
        assert_eq!((hero.hp, hero.poison), (100, 0));
        assert_eq!(hero.poison_tick(POISON_STEP), 0);
    }

    #[test]
    fn heat_wears_you_down_but_never_kills() {
        let mut hero = Hero::new(&mut rand::rng());
        hero.max_hp = 200;
        hero.hp = 200;
        assert_eq!(hero.scorch(), 4);
        assert_eq!(hero.hp, 196);
        hero.hp = 3;
        assert_eq!(hero.scorch(), 2);
        assert_eq!(hero.scorch(), 0);
        assert_eq!(hero.hp, 1);
    }

    fn sword(name: &str) -> Weapon {
        Weapon {
            name: name.into(),
            kind: "Sword".into(),
            hands: 1,
            range: 0.0,
            attack_speed: 1.0,
            rarity: Rarity::Common,
            quality: Quality::Standard,
        }
    }

    fn bare_hero() -> Hero {
        Hero {
            gender: Gender::Male,
            level: 1,
            xp: 0,
            max_hp: 60,
            hp: 60,
            weapon: None,
            armor: None,
            helmet: None,
            bag: Vec::new(),
            gold: 0,
            pack: Pack::default(),
            poison: 0,
            cooled: 0,
            arena_best: 0,
            blessing: None,
            bestiary: BTreeMap::new(),
        }
    }

    #[test]
    fn equipping_swaps_old_item_into_bag() {
        let mut hero = bare_hero();
        hero.weapon = Some(sword("Old"));
        hero.bag.push(Item::Weapon(sword("New")));

        hero.equip_from_bag(0);

        assert_eq!(hero.weapon.as_ref().unwrap().name, "New");
        assert_eq!(hero.bag, vec![Item::Weapon(sword("Old"))]);
    }

    #[test]
    fn weapon_raises_attack() {
        let mut hero = bare_hero();
        let unarmed = hero.stats().attack;
        hero.weapon = Some(sword("Blade"));
        assert!(hero.stats().attack > unarmed);
    }

    #[test]
    fn gaining_xp_levels_up_and_carries_over() {
        let mut hero = bare_hero();
        let needed = hero.xp_to_next_level();
        let attack_before = hero.stats().attack;

        let levels = hero.gain_xp(needed + 3);

        assert_eq!(levels, vec![2]);
        assert_eq!(hero.xp, 3);
        assert_eq!(hero.max_hp, 60 + HP_PER_LEVEL);
        assert_eq!(hero.stats().attack, attack_before + STRENGTH_PER_LEVEL);
    }

    #[test]
    fn big_xp_reward_can_give_several_levels() {
        let mut hero = bare_hero();
        let levels = hero.gain_xp(xp_to_next_level(1) + xp_to_next_level(2));
        assert_eq!(levels, vec![2, 3]);
        assert_eq!(hero.xp, 0);
    }

    #[test]
    fn selling_and_buying_move_gold() {
        let mut hero = bare_hero();
        hero.bag.push(Item::Weapon(sword("Spare")));
        assert!(!hero.can_buy(Supply::Whetstone));

        hero.gold = Supply::Whetstone.price() - sell_price(&hero.bag[0]);
        hero.sell_from_bag(0);
        assert!(hero.bag.is_empty());
        assert!(hero.can_buy(Supply::Whetstone));

        hero.buy(Supply::Whetstone);
        assert_eq!(hero.gold, 0);
        assert_eq!(hero.pack.whetstones, 1);
    }

    #[test]
    fn heal_is_capped_at_max_hp() {
        let mut hero = bare_hero();
        hero.take_damage(5);
        assert_eq!(hero.heal(20), 5);
        assert_eq!(hero.hp, hero.max_hp);
    }
}
