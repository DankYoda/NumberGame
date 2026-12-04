use rand::Rng;

use crate::gear::{Item, Rarity, CATALOG};
use crate::hero::{Blessing, Hero, POISON_BATTLE, POISON_LENGTH};
use crate::monster::{Intent, Monster, Quirk, DRAIN_FRACTION, ETHEREAL_DODGE, VOLATILE_BURST};
use crate::shop::{Pack, Supply, TONIC_DAMAGE_TAKEN, WHETSTONE_BONUS};
use crate::status::Effect;
use crate::world::Zone;

pub const STARTING_POTIONS: u32 = 3;
/// Potions restore this fraction of max HP.
const POTION_HEAL: f32 = 0.35;
const CRIT_CHANCE: f64 = 0.10;
/// Chance of a piece of loot after beating a regular monster. Rare Elites and bosses always drop one.
const LOOT_CHANCE: f64 = 0.5;
/// Chance of a second piece of loot after beating a Rare Elite.
const ELITE_BONUS_LOOT_CHANCE: f64 = 0.75;
/// Shrine blessing combat modifiers.
const KEENNESS_ATTACK_BONUS: f32 = 1.15;
const KEENNESS_CRIT_BONUS: f64 = 0.25;
const WARD_DAMAGE_TAKEN: f32 = 0.80;
const MENDING_WIN_HEAL: f32 = 0.10;
/// Defending against a light attack strikes back for this fraction of your attack.
const RIPOSTE_POWER: f32 = 0.5;
/// Bracing against a heavy attack boosts your next strike by this much.
pub const BRACE_BONUS: f32 = 2.0;
const HEAVY_POWER: f32 = 2.0;
const HEAVY_ACCURACY: u32 = 85;
/// Guarding cuts damage to this fraction, or to `HEAVY_GUARD` against a telegraphed heavy attack.
const GUARD: f32 = 0.5;
const HEAVY_GUARD: f32 = 0.25;
/// Stamina: Attack and Defend build it, Power Attack spends it.
pub const MAX_STAMINA: u32 = 4;
pub const STARTING_STAMINA: u32 = 2;
pub const ATTACK_STAMINA_GAIN: u32 = 1;
pub const DEFEND_STAMINA_GAIN: u32 = 2;
pub const POWER_ATTACK_COST: u32 = 3;
pub const POWER_ATTACK_MULTIPLIER: f32 = 2.0;
pub const POWER_ATTACK_ACCURACY: u32 = 75;
/// Power attacks are this much more likely to inflict their weapon's status effect.
const POWER_ATTACK_EFFECT_MULTIPLIER: f64 = 2.0;
/// Battles start this far apart. Monsters must close to 0 (melee) to attack.
pub const START_DISTANCE: u32 = 2;
pub const MAX_DISTANCE: u32 = 4;
/// Stamina spent to fall back a step.
pub const RETREAT_COST: u32 = 2;
/// Bows fired at point-blank range do this fraction of their damage.
pub const POINT_BLANK_MULTIPLIER: f32 = 0.6;
/// Each bite of a pounce.
const POUNCE_POWER: f32 = 0.6;
/// Each stack of a Mycelid's hex takes this much off the hero's blows, up to `MAX_HEX` stacks.
pub const HEX_WEAKEN: f32 = 0.10;
pub const MAX_HEX: u32 = 3;
/// When a splitting monster falls, the smaller one that bursts out has this much of its HP and attack.
const SPLIT_HP: f32 = 0.5;
const SPLIT_ATTACK: f32 = 0.75;
/// The smaller one is worth this much more XP, since the hero had to beat it twice.
const SPLIT_XP: f32 = 1.5;
/// A swarm's ordinary attack: this many stings, each this strong.
const SWARM_STINGS: u32 = 3;
const SWARM_POWER: f32 = 0.45;
/// A doppelganger copies this much of the hero's attack (and all of their armor).
const MIMIC_ATTACK: f32 = 0.85;
/// Chance a struck wisp blinks back out of reach.
const BLINK_AWAY: f64 = 0.35;
/// How much an evasive monster takes off a power attack's accuracy.
pub const EVASIVE_DODGE: u32 = 35;
/// A thunderbird's gathered lightning.
const LIGHTNING_POWER: f32 = 2.6;
const LIGHTNING_ACCURACY: u32 = 95;
/// A sandworm bursting up from underground.
const ERUPT_POWER: f32 = 2.2;
const ERUPT_ACCURACY: u32 = 90;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Reliable hit with your weapon. Builds stamina.
    Attack,
    /// Big hit that sometimes misses. Costs stamina.
    PowerAttack,
    /// Take reduced damage this turn. Always goes first. Ripostes light attacks and braces against heavy ones.
    Defend,
    /// Heal. Always goes first.
    Potion,
    /// Step toward the monster. Always goes first.
    Advance,
    /// Fall back a step, out of reach of a melee attack. Costs stamina. Always goes first.
    Retreat,
    /// Attempt to escape back to the overworld. Always goes first. Not allowed in the Pit.
    Flee,
    /// Use a supply from your pack. Always goes first.
    Use(Supply),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Won,
    Lost,
    Fled,
}

/// Who took a hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Hero,
    Monster,
}

/// What kind of attack or effect produced a [`Hit`], used to pick its stage animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitKind {
    Melee,
    Power,
    Ranged,
    Bleed,
    Burst,
}

/// One of the hero's blows, before it lands (or doesn't).
struct Strike {
    power: f32,
    /// Chance to hit, in percent.
    accuracy: u32,
    /// How well the hero's weapon suits this monster, for the log.
    effectiveness: f32,
    crit_chance: f64,
    kind: HitKind,
}

/// One landed hit, in the order it happened this turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub target: Target,
    pub damage: u32,
    pub critical: bool,
    pub kind: HitKind,
}

pub struct Battle {
    pub monster: Monster,
    /// Free potions for this battle. Bought ones wait in `pack`.
    pub potions: u32,
    pub turn: u32,
    pub log: Vec<String>,
    pub outcome: Option<Outcome>,
    /// Gear rolled when the battle is won.
    pub loot: Vec<Item>,
    /// Gold rolled when the battle is won.
    pub gold: u32,
    /// The hero's supplies, carried into the fight. What's left comes back out after a win.
    pub pack: Pack,
    /// A whetstone is in use: harder strikes for the rest of the fight.
    pub sharpened: bool,
    /// An ironbark tonic is in use: less damage taken for the rest of the fight.
    pub fortified: bool,
    /// What the monster will do this turn. Shown to the player in advance.
    pub intent: Intent,
    /// The hero's next strike gets `BRACE_BONUS`.
    pub braced: bool,
    pub stamina: u32,
    /// Steps between hero and monster. 0 is melee.
    pub distance: u32,
    /// Every hit landed during the latest turn: strikes, ripostes, and bleeding.
    pub hits: Vec<Hit>,
    /// The hero fell under a siren's song and will lose their next turn.
    pub entranced: bool,
    /// Stacks of a Mycelid's hex on the hero, each weakening their blows.
    pub hexed: u32,
    /// Which wave of the Pit this is, if it's an arena bout rather than a fight out in the wild.
    pub arena: Option<u32>,
    /// Whose zone's mini boss this is (or the crater's Heart), if it's a boss fight.
    pub boss: Option<Zone>,
    defending: bool,
}

impl Battle {
    pub fn new(hero: &Hero, monster: Monster, pack: Pack) -> Self {
        let mut rng = rand::rng();
        let intent = monster.choose_intent(STARTING_POTIONS + pack.potions, START_DISTANCE, &mut rng);
        let mut battle = Battle {
            log: vec![format!("A {} appears!", monster.name)],
            monster,
            potions: STARTING_POTIONS,
            turn: 0,
            outcome: None,
            loot: Vec::new(),
            gold: 0,
            pack,
            sharpened: false,
            fortified: false,
            intent,
            braced: false,
            stamina: STARTING_STAMINA,
            distance: START_DISTANCE,
            hits: Vec::new(),
            entranced: false,
            hexed: 0,
            arena: None,
            boss: None,
            defending: false,
        };
        // A doppelganger takes on the hero's own shape: their strength, and their armor.
        if battle.monster.has(Quirk::Mimic) {
            let stats = hero.stats();
            let monster = &mut battle.monster;
            monster.attack = monster.attack.max((stats.attack as f32 * MIMIC_ATTACK).round() as u32);
            monster.armor = monster.armor.max(stats.protection);
            let weapon = hero.weapon.as_ref().map_or("bare fists".to_string(), |w| w.kind.to_lowercase());
            battle.log.push(format!("The {} ripples and takes on your shape, down to a copy of your {weapon}!", monster.name));
        }
        if Battle::reach(hero) >= START_DISTANCE {
            battle.log.push("It's still at a distance. Your bow can reach it.".to_string());
        } else {
            battle.log.push("It's still at a distance. Close in or let it come to you.".to_string());
        }
        match hero.active_blessing() {
            Some(Blessing::Ward) => {
                battle.braced = true;
                battle.log.push("The Shrine of Ward braces your stance.".to_string());
            }
            Some(Blessing::Wind) => {
                battle.gain_stamina(1);
                battle.log.push("The Shrine of Wind quickens your step (+1 stamina).".to_string());
            }
            _ => {}
        }
        battle
    }

    /// Starts the fight at melee range because a chasing monster caught the hero on the map.
    pub fn start_ambushed(&mut self) {
        let mut rng = rand::rng();
        self.distance = 0;
        self.intent = self.monster.choose_intent(self.potions_left(), self.distance, &mut rng);
        self.log.pop();
        self.log.push("It's right on top of you! Raise your guard or strike back.".to_string());
    }

    /// Rewards catching an unalerted monster off guard with bonus opening stamina.
    pub fn start_surprised(&mut self) {
        self.gain_stamina(1);
        self.log.push("Caught off guard! +1 stamina.".to_string());
    }

    /// How far away the hero can attack from: the bow's range, or 0 for melee.
    pub fn reach(hero: &Hero) -> u32 {
        hero.weapon.as_ref().map_or(0, |w| w.range.max(0.0) as u32)
    }

    pub fn can_attack(&self, hero: &Hero) -> bool {
        self.distance <= Battle::reach(hero)
    }

    pub fn can_advance(&self) -> bool {
        self.distance > 0
    }

    pub fn can_retreat(&self) -> bool {
        self.distance < MAX_DISTANCE && self.stamina >= RETREAT_COST
    }

    /// Whether fleeing is allowed (everywhere outside the Pit).
    pub fn can_flee(&self) -> bool {
        self.arena.is_none()
    }

    /// Percentage chance (0..=100) of escaping this turn: higher from a distance, faster when you
    /// outpace the monster, and guaranteed at distance 3+ or while the monster is stunned/pinned.
    pub fn flee_chance(&self, hero: &Hero) -> u32 {
        if !self.can_flee() {
            return 0;
        }
        if self.distance >= 3 || self.monster.statuses.stunned || (self.monster.statuses.pinned > 0 && self.distance > 0) {
            return 100;
        }
        let base: i32 = match self.distance {
            0 => 45,
            1 => 65,
            _ => 85,
        };
        let speed_bonus = ((hero.stats().speed as i32 - self.monster.speed as i32) * 3).clamp(-20, 25);
        (base + speed_bonus).clamp(25, 95) as u32
    }

    /// True when firing a bow at a monster in melee range.
    pub fn point_blank(&self, hero: &Hero) -> bool {
        self.distance == 0 && Battle::reach(hero) > 0
    }

    /// Free potions plus bought ones.
    pub fn potions_left(&self) -> u32 {
        self.potions + self.pack.potions
    }

    /// Uses up a potion, free ones first. Returns false if there were none.
    fn take_potion(&mut self) -> bool {
        if self.potions > 0 {
            self.potions -= 1;
            true
        } else {
            self.pack.take(Supply::Potion)
        }
    }

    pub fn can_use_potion(&self, hero: &Hero) -> bool {
        self.potions_left() > 0 && hero.hp < hero.max_hp
    }

    /// Whether a supply can be used right now: you have one, and it would do something.
    pub fn can_use(&self, hero: &Hero, supply: Supply) -> bool {
        let useful = match supply {
            Supply::Potion => return self.can_use_potion(hero),
            Supply::Whetstone => !self.sharpened,
            Supply::IronbarkTonic => !self.fortified,
            Supply::StaminaDraught => self.stamina < MAX_STAMINA,
            Supply::Antidote => hero.poison > 0,
        };
        useful && self.pack.count(supply) > 0
    }

    pub fn can_power_attack(&self) -> bool {
        self.stamina >= POWER_ATTACK_COST
    }

    fn gain_stamina(&mut self, amount: u32) {
        self.stamina = (self.stamina + amount).min(MAX_STAMINA);
    }

    /// The hero's attack against this monster, before any per-strike modifiers.
    fn base_power(&self, hero: &Hero) -> f32 {
        let keen = if hero.active_blessing() == Some(Blessing::Keenness) { KEENNESS_ATTACK_BONUS } else { 1.0 };
        hero.stats().attack as f32
            * self.monster.weapon_multiplier(hero.weapon.as_ref())
            * if self.sharpened { WHETSTONE_BONUS } else { 1.0 }
            * keen
            * (1.0 - HEX_WEAKEN * self.hexed as f32)
    }

    /// Power of a normal attack right now, counting weapon effectiveness, supplies, bracing and point-blank shots.
    pub fn strike_power(&self, hero: &Hero) -> f32 {
        let brace = if self.braced { BRACE_BONUS } else { 1.0 };
        let point_blank = if self.point_blank(hero) { POINT_BLANK_MULTIPLIER } else { 1.0 };
        self.base_power(hero) * brace * point_blank
    }

    /// Runs one full turn: the hero's action plus the monster's.
    pub fn take_turn(&mut self, hero: &mut Hero, action: Action) {
        let allowed = match action {
            Action::Potion => self.can_use_potion(hero),
            Action::Attack => self.can_attack(hero),
            Action::PowerAttack => self.can_attack(hero) && self.can_power_attack(),
            Action::Advance => self.can_advance(),
            Action::Retreat => self.can_retreat(),
            Action::Flee => self.can_flee(),
            Action::Use(supply) => self.can_use(hero, supply),
            Action::Defend => true,
        };
        if self.outcome.is_some() || !allowed {
            return;
        }

        let mut rng = rand::rng();
        self.hits.clear();
        self.turn += 1;
        self.log.push(format!("--- Turn {} ---", self.turn));

        // Entranced by a song, the hero just stands there while the monster acts.
        if std::mem::take(&mut self.entranced) {
            self.log.push("You stand entranced by the song, and can't move!".to_string());
            self.monster_acts(hero, &mut rng);
            self.check_outcome(hero, &mut rng);
            self.end_turn(hero, &mut rng);
            return;
        }

        // Defending, potions, moving and fleeing always go first; otherwise the faster side acts first.
        let hero_speed = hero.stats().speed;
        let hero_first = match action {
            Action::Defend | Action::Potion | Action::Advance | Action::Retreat | Action::Flee | Action::Use(_) => true,
            _ if hero_speed == self.monster.speed => rng.random_bool(0.5),
            _ => hero_speed > self.monster.speed,
        };

        if hero_first {
            self.hero_acts(hero, action, &mut rng);
            if !self.check_outcome(hero, &mut rng) {
                self.monster_acts(hero, &mut rng);
                self.check_outcome(hero, &mut rng);
            }
        } else {
            self.monster_acts(hero, &mut rng);
            if !self.check_outcome(hero, &mut rng) {
                self.hero_acts(hero, action, &mut rng);
                self.check_outcome(hero, &mut rng);
            }
        }

        self.end_turn(hero, &mut rng);
    }

    fn hero_acts(&mut self, hero: &mut Hero, action: Action, rng: &mut impl Rng) {
        let weapon_name = hero.weapon.as_ref().map_or("fists".to_string(), |w| w.kind.to_lowercase());
        let effectiveness = self.monster.weapon_multiplier(hero.weapon.as_ref());

        match action {
            Action::Attack | Action::PowerAttack => {
                let scales = self.monster.strike_multiplier(action == Action::PowerAttack);
                let power = self.strike_power(hero) * scales;
                let effectiveness = effectiveness * scales;
                let was_braced = self.braced;
                if self.braced {
                    self.braced = false;
                    self.log.push("You strike from a braced stance!".to_string());
                }
                let ranged = Battle::reach(hero) > 0;
                let crit_chance = CRIT_CHANCE + if hero.active_blessing() == Some(Blessing::Keenness) { KEENNESS_CRIT_BONUS } else { 0.0 };
                let landed = if action == Action::Attack {
                    self.gain_stamina(ATTACK_STAMINA_GAIN);
                    let verb = if ranged { "shoot" } else { "strike" };
                    let kind = if ranged {
                        HitKind::Ranged
                    } else if was_braced {
                        HitKind::Power
                    } else {
                        HitKind::Melee
                    };
                    let strike = Strike { power, accuracy: 95, effectiveness, crit_chance, kind };
                    self.hero_strike(format!("You {verb} with your {weapon_name}."), strike, rng)
                } else {
                    self.stamina -= POWER_ATTACK_COST;
                    let message = format!("You wind up a power attack with your {weapon_name}!");
                    let power = power * POWER_ATTACK_MULTIPLIER;
                    let kind = if ranged { HitKind::Ranged } else { HitKind::Power };
                    let accuracy =
                        if self.monster.has(Quirk::Evasive) { POWER_ATTACK_ACCURACY - EVASIVE_DODGE } else { POWER_ATTACK_ACCURACY };
                    self.hero_strike(message, Strike { power, accuracy, effectiveness, crit_chance, kind }, rng)
                };
                if landed && !self.monster.is_defeated() {
                    let chance_multiplier = if action == Action::PowerAttack { POWER_ATTACK_EFFECT_MULTIPLIER } else { 1.0 };
                    self.try_inflict(hero, chance_multiplier, rng);
                }
                // A struck wisp often blinks back out of reach, unless something's holding it.
                if landed
                    && !self.monster.is_defeated()
                    && self.monster.has(Quirk::Blink)
                    && self.distance == 0
                    && self.monster.statuses.pinned == 0
                    && !self.monster.statuses.stunned
                    && rng.random_bool(BLINK_AWAY)
                {
                    self.distance = START_DISTANCE;
                    self.log.push(format!("The {} winks out and reappears out of reach!", self.monster.name));
                }
            }
            Action::Defend => {
                self.defending = true;
                self.gain_stamina(DEFEND_STAMINA_GAIN);
                self.log.push("You raise your guard.".to_string());
            }
            Action::Potion | Action::Use(Supply::Potion) => {
                self.take_potion();
                let healed = hero.heal((hero.max_hp as f32 * POTION_HEAL).round() as u32);
                self.log.push(format!("You drink a potion and restore {healed} HP."));
            }
            Action::Advance => {
                self.distance -= 1;
                self.log.push(if self.distance == 0 {
                    format!("You close in on the {}.", self.monster.name)
                } else {
                    "You step forward.".to_string()
                });
            }
            Action::Retreat => {
                self.stamina -= RETREAT_COST;
                self.distance += 1;
                self.log.push("You fall back a step.".to_string());
            }
            Action::Flee => {
                let chance = self.flee_chance(hero);
                if rng.random_range(1..=100) <= chance {
                    self.outcome = Some(Outcome::Fled);
                    self.log.push("You break away and escape!".to_string());
                } else {
                    self.log.push(format!("You try to flee, but the {} cuts off your escape!", self.monster.name));
                }
            }
            Action::Use(supply) => {
                self.pack.take(supply);
                let message = match supply {
                    Supply::Potion => unreachable!("handled with Action::Potion"),
                    Supply::Whetstone => {
                        self.sharpened = true;
                        format!("You hone your {weapon_name}. Your strikes hit harder!")
                    }
                    Supply::IronbarkTonic => {
                        self.fortified = true;
                        "You down an ironbark tonic. Your skin hardens like bark!".to_string()
                    }
                    Supply::StaminaDraught => {
                        self.stamina = MAX_STAMINA;
                        "You gulp a stamina draught and feel your strength return!".to_string()
                    }
                    Supply::Antidote => {
                        hero.poison = 0;
                        "You drink an antidote. The venom burns away.".to_string()
                    }
                };
                self.log.push(message);
            }
        }
    }

    /// Returns whether the strike landed.
    fn hero_strike(&mut self, message: String, strike: Strike, rng: &mut impl Rng) -> bool {
        let Strike { power, accuracy, effectiveness, crit_chance, kind } = strike;
        self.log.push(message);
        if rng.random_range(1..=100) > accuracy {
            self.log.push("You miss!".to_string());
            return false;
        }
        if self.shelled() {
            let miss = if self.intent == Intent::Burrow { "hits only sand. It's underground!" } else { "glances off its shell!" };
            self.log.push(format!("Your blow {miss}"));
            return false;
        }
        if self.monster.has(Quirk::Ethereal) && rng.random_bool(ETHEREAL_DODGE) {
            self.log.push(format!("Your blow passes straight through the {}!", self.monster.name));
            return false;
        }
        let critical = rng.random_bool(crit_chance);
        let damage = self.damage_to_monster(if critical { power * 1.5 } else { power }, rng);
        self.hit_monster(damage, critical, kind);
        if critical {
            self.log.push("A critical hit!".to_string());
        }
        self.log.push(format!("The {} takes {damage} damage.{}", self.monster.name, effectiveness_note(effectiveness)));
        true
    }

    /// Rolls the hero's weapon effect after a hit.
    fn try_inflict(&mut self, hero: &Hero, chance_multiplier: f64, rng: &mut impl Rng) {
        let Some((effect, chance)) = hero.weapon.as_ref().and_then(|w| Effect::for_weapon(&w.kind)) else {
            return;
        };
        if rng.random_bool((chance * chance_multiplier).min(1.0)) {
            self.inflict(effect, hero.stats().attack);
        }
    }

    fn inflict(&mut self, effect: Effect, hero_attack: u32) {
        let name = self.monster.name.clone();
        if !self.monster.statuses.apply(effect, hero_attack) {
            return;
        }
        let message = match effect {
            Effect::Bleed => format!("The {name} is bleeding!"),
            Effect::Weaken => format!("The {name} is weakened and will hit softer!"),
            Effect::Sunder => format!("You sunder the {name}'s defenses!"),
            Effect::Stun => format!("The {name} is stunned!"),
            Effect::Pin => {
                // Pinning roots the monster at a distance, and cancels any special move in melee.
                if self.intent != Intent::Advance {
                    self.intent = Intent::Light;
                }
                if self.distance > 0 {
                    format!("The {name} is pinned in place and can't advance!")
                } else {
                    format!("The {name} is pinned in place and can only make basic attacks!")
                }
            }
        };
        self.log.push(message);
    }

    /// Whether the monster is tucked up in its shell or burrowed underground this turn, so
    /// nothing gets through.
    pub fn shelled(&self) -> bool {
        matches!(self.intent, Intent::Shell | Intent::Burrow) && self.distance == 0 && !self.monster.statuses.stunned
    }

    /// Whether the monster's move this turn is a big telegraphed one, which guarding blunts most.
    fn heavy_intent(&self) -> bool {
        matches!(self.intent, Intent::Heavy | Intent::Erupt | Intent::Lightning)
    }

    /// A free counterattack after guarding. Never misses.
    fn riposte(&mut self, hero: &Hero, rng: &mut impl Rng) {
        if hero.is_defeated() || self.monster.is_defeated() {
            return;
        }
        let power = self.base_power(hero) * RIPOSTE_POWER;
        let damage = self.damage_to_monster(power, rng);
        self.hit_monster(damage, false, HitKind::Melee);
        self.log.push(format!("You riposte for {damage} damage!"));
    }

    fn damage_to_monster(&self, power: f32, rng: &mut impl Rng) -> u32 {
        let roll = rng.random_range(0.85..=1.0);
        (power * roll * self.monster.damage_taken_multiplier()).round().max(1.0) as u32
    }

    fn monster_acts(&mut self, hero: &mut Hero, rng: &mut impl Rng) {
        let name = self.monster.name.clone();
        if self.monster.statuses.consume_stun() {
            self.log.push(format!("The {name} is stunned and can't act!"));
            return;
        }
        if self.distance > 0 {
            if self.intent != Intent::Advance {
                self.log.push(format!("You're out of reach. The {name}'s attack hits only air!"));
            }
            if self.monster.statuses.pinned > 0 {
                self.log.push(format!("The {name} strains against the arrows pinning it."));
                return;
            }
            self.distance = self.distance.saturating_sub(self.monster.stride());
            self.log.push(if self.distance == 0 { format!("The {name} is upon you!") } else { format!("The {name} closes in.") });
            return;
        }
        let power = self.monster.attack_power();

        match self.intent {
            // A monster that planned to advance but finds you already in reach just attacks.
            // A swarm stings several times at once, each sting weak; armor and guarding count for more.
            Intent::Light | Intent::Advance if self.monster.has(Quirk::Swarm) => {
                for _ in 0..SWARM_STINGS {
                    if hero.is_defeated() {
                        break;
                    }
                    self.monster_hits(hero, self.monster.attack_name, power * SWARM_POWER, 95, rng);
                }
                if self.defending {
                    self.riposte(hero, rng);
                }
            }
            Intent::Light | Intent::Advance => {
                self.monster_hits(hero, self.monster.attack_name, power, 95, rng);
                if self.defending {
                    self.riposte(hero, rng);
                }
            }
            Intent::Heavy => {
                self.monster_hits(hero, self.monster.heavy_name, power * HEAVY_POWER, HEAVY_ACCURACY, rng);
                if self.defending && !hero.is_defeated() {
                    self.braced = true;
                    self.log.push(format!("You brace against the blow. Your next strike gets +{}%!", pct(BRACE_BONUS)));
                }
            }
            Intent::Pounce => {
                self.monster_hits(hero, "Pounce", power * POUNCE_POWER, 90, rng);
                if !hero.is_defeated() {
                    self.monster_hits(hero, self.monster.attack_name, power * POUNCE_POWER, 90, rng);
                }
                if self.defending {
                    self.riposte(hero, rng);
                }
            }
            Intent::Shell => self.log.push(format!("The {name} stays tucked up in its shell.")),
            Intent::Burrow => self.log.push(format!("The {name} vanishes under the sand. The ground trembles...")),
            Intent::Charge => self.log.push(format!("Lightning gathers around the {name}. It's going to strike next!")),
            Intent::Lightning => {
                if self.defending {
                    self.log.push(format!("The {name} calls down the lightning, but your guard grounds it harmlessly!"));
                } else {
                    self.monster_hits(hero, "Lightning", power * LIGHTNING_POWER, LIGHTNING_ACCURACY, rng);
                }
            }
            Intent::Warp => {
                if self.defending {
                    self.log.push("The starlight twists around you, but you hold steady.".to_string());
                } else {
                    self.stamina = 0;
                    self.braced = false;
                    self.log.push(format!("The {name} twists the starlight around you. Your stamina drains away!"));
                }
            }
            Intent::Erupt => {
                self.monster_hits(hero, "Eruption", power * ERUPT_POWER, ERUPT_ACCURACY, rng);
                if self.defending && !hero.is_defeated() {
                    self.braced = true;
                    self.log.push(format!("You brace against the eruption. Your next strike gets +{}%!", pct(BRACE_BONUS)));
                }
            }
            Intent::Song => {
                if self.defending {
                    self.log.push(format!("The {name} sings, but you steel yourself against the song."));
                } else {
                    self.entranced = true;
                    self.log.push(format!("The {name}'s song washes over you. You're entranced, and will lose your next turn!"));
                }
            }
            Intent::Steal => {
                if self.defending {
                    self.log.push(format!("The {name} grabs for your potions, but you guard your pack!"));
                    self.riposte(hero, rng);
                } else if self.take_potion() {
                    self.log.push(format!("The {name} snatches one of your potions!"));
                } else {
                    self.log.push(format!("The {name} rummages for potions but finds none."));
                }
            }
        }
    }

    /// One attack against the hero, after accuracy, dodge, armor and guarding.
    fn monster_hits(&mut self, hero: &mut Hero, move_name: &str, power: f32, accuracy: u32, rng: &mut impl Rng) {
        let stats = hero.stats();
        self.log.push(format!("The {} uses {move_name}!", self.monster.name));

        if rng.random_range(1..=100) > accuracy {
            self.log.push("It misses!".to_string());
            return;
        }
        if rng.random_bool(stats.dodge as f64) {
            self.log.push("You dodge out of the way!".to_string());
            return;
        }

        let ward = if hero.active_blessing() == Some(Blessing::Ward) { WARD_DAMAGE_TAKEN } else { 1.0 };
        let mut damage = power
            * rng.random_range(0.85..=1.0)
            * stats.damage_taken_multiplier()
            * if self.fortified { TONIC_DAMAGE_TAKEN } else { 1.0 }
            * ward;
        if self.defending {
            damage *= if self.heavy_intent() { HEAVY_GUARD } else { GUARD };
        }
        let damage = damage.round().max(1.0) as u32;
        let kind = if self.heavy_intent() { HitKind::Power } else { HitKind::Melee };
        self.hit_hero(hero, damage, kind);
        self.log.push(if self.defending {
            format!("Your guard holds. You take {damage} damage.")
        } else {
            format!("You take {damage} damage.")
        });
        if self.monster.has(Quirk::Hex) {
            if self.defending {
                self.log.push("You ward off the hex behind your guard.".to_string());
            } else if self.hexed < MAX_HEX {
                self.hexed += 1;
                self.log.push(format!(
                    "The hex sinks into your arms. Your blows are {}% weaker!",
                    (HEX_WEAKEN * self.hexed as f32 * 100.0).round()
                ));
            }
        }
        if self.monster.has(Quirk::Venom) {
            if self.defending {
                self.log.push("The sting skids off your guard.".to_string());
            } else {
                if hero.poison == 0 {
                    self.log.push("Venom burns in the wound. You're poisoned!".to_string());
                }
                hero.poison = POISON_LENGTH;
            }
        }
        if self.monster.has(Quirk::Drains) {
            let drained = self.monster.heal((damage as f32 * DRAIN_FRACTION).round() as u32);
            if drained > 0 {
                self.log.push(format!("The {} drains {drained} HP from you.", self.monster.name));
            }
        }
    }

    fn hit_monster(&mut self, damage: u32, critical: bool, kind: HitKind) {
        self.monster.take_damage(damage);
        self.hits.push(Hit { target: Target::Monster, damage, critical, kind });
    }

    fn hit_hero(&mut self, hero: &mut Hero, damage: u32, kind: HitKind) {
        hero.take_damage(damage);
        self.hits.push(Hit { target: Target::Hero, damage, critical: false, kind });
    }

    /// Status effects and monster passives, then pick (and telegraph) the next move.
    fn end_turn(&mut self, hero: &mut Hero, rng: &mut impl Rng) {
        self.defending = false;
        if self.outcome.is_some() {
            return;
        }

        let venom = hero.poison_tick(POISON_BATTLE);
        if venom > 0 {
            self.hits.push(Hit { target: Target::Hero, damage: venom, critical: false, kind: HitKind::Bleed });
            self.log.push(format!("The poison burns. You take {venom} damage."));
        }

        let bleed = self.monster.statuses.bleed_tick();
        if bleed > 0 {
            self.hit_monster(bleed, false, HitKind::Bleed);
            self.log.push(format!("The {} bleeds for {bleed} damage.", self.monster.name));
        }
        self.monster.statuses.tick_down();
        if self.check_outcome(hero, rng) {
            return;
        }

        // The Crater's Heart changes how it fights as it weakens. Each new phase gives the hero a
        // moment to catch their breath.
        if self.monster.phase > 0 && self.monster.phase_for_hp() > self.monster.phase {
            let phase = self.monster.phase_for_hp();
            self.monster.enter_phase(phase);
            self.stamina = MAX_STAMINA;
            self.log.push(match phase {
                2 => "The Heart cracks open and begins to sing. Its touch turns venomous!".to_string(),
                _ => "The Heart shatters into a burning fury and burrows into the crater floor!".to_string(),
            });
            self.log.push("You catch your breath. Stamina refilled.".to_string());
        }

        let monster = &mut self.monster;
        let healed = monster.heal(monster.regen_amount());
        if healed > 0 {
            self.log.push(format!("The {} regenerates {healed} HP.", monster.name));
        }
        if monster.has(Quirk::Berserker) && !monster.enraged && monster.hp * 2 < monster.max_hp {
            monster.enraged = true;
            self.log.push(format!("The {} flies into a rage!", monster.name));
        }

        let (burrowed, charged) = (self.intent == Intent::Burrow, self.intent == Intent::Charge);
        self.intent = self.monster.choose_intent(self.potions_left(), self.distance, rng);
        // Whatever goes down must come up: a burrowed monster always erupts next. Likewise,
        // gathered lightning always strikes.
        if burrowed {
            self.intent = Intent::Erupt;
        }
        if charged {
            self.intent = Intent::Lightning;
        }
        // An entranced hero can't guard, so a second song in a row would always land. The siren
        // presses her advantage with a plain attack instead.
        if self.entranced && self.intent == Intent::Song {
            self.intent = Intent::Light;
        }
    }

    /// Ends the battle if someone is down. Returns true if it's over.
    fn check_outcome(&mut self, hero: &mut Hero, rng: &mut impl Rng) -> bool {
        if self.outcome.is_some() {
            return true;
        }
        if hero.is_defeated() {
            self.outcome = Some(Outcome::Lost);
            self.log.push("You collapse...".to_string());
        } else if self.monster.is_defeated() && self.monster.has(Quirk::Splits) && !self.monster.split {
            // It bursts, and a smaller one carries on the fight.
            let monster = &mut self.monster;
            monster.split = true;
            monster.max_hp = ((monster.max_hp as f32 * SPLIT_HP).round() as u32).max(1);
            monster.hp = monster.max_hp;
            monster.attack = ((monster.attack as f32 * SPLIT_ATTACK).round() as u32).max(1);
            monster.xp = (monster.xp as f32 * SPLIT_XP).round() as u32;
            monster.statuses = Default::default();
            self.log.push(format!("The {} bursts in a cloud of spores, and a smaller one tumbles out!", monster.name));
            return false;
        } else if self.monster.is_defeated() {
            self.outcome = Some(Outcome::Won);
            self.gold = self.monster.roll_gold(rng);
            self.log.push(format!("The {} is defeated! You gain {} XP and {} gold.", self.monster.name, self.monster.xp, self.gold));
            if self.monster.has(Quirk::Volatile) {
                // The burst singes but never kills: the fight is already won.
                let burst = ((self.monster.attack as f32 * VOLATILE_BURST).round() as u32).min(hero.hp.saturating_sub(1));
                if burst > 0 {
                    self.hit_hero(hero, burst, HitKind::Burst);
                    self.log.push(format!("The {} bursts into flame as it falls! You take {burst} damage.", self.monster.name));
                }
            }
            if hero.active_blessing() == Some(Blessing::Mending) {
                let healed = hero.heal((hero.max_hp as f32 * MENDING_WIN_HEAL).round().max(1.0) as u32);
                if healed > 0 {
                    self.log.push(format!("The Shrine of Mending restores {healed} HP."));
                }
            }
            let danger = self.monster.danger;
            if self.monster.elite || self.monster.boss {
                self.loot.push(CATALOG.roll_loot_min_rarity(Rarity::Rare, danger, rng));
                if self.monster.elite && rng.random_bool(ELITE_BONUS_LOOT_CHANCE) {
                    self.loot.push(CATALOG.roll_loot(danger, rng));
                }
            } else if rng.random_bool(LOOT_CHANCE) {
                self.loot.push(CATALOG.roll_loot(danger, rng));
            }
        }
        self.outcome.is_some()
    }
}

/// Log suffix when the weapon is unusually good or bad against the monster.
fn effectiveness_note(effectiveness: f32) -> &'static str {
    if effectiveness > 1.0 {
        " It's weak to that!"
    } else if effectiveness < 1.0 {
        " It resists that."
    } else {
        ""
    }
}

/// 1.5 -> 50
fn pct(multiplier: f32) -> u32 {
    ((multiplier - 1.0) * 100.0).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Zone;

    /// One of the monsters roaming the starting meadow.
    fn meadow_monster() -> Monster {
        Monster::spawn(Zone::Greenhollow.monsters(), Zone::Greenhollow.danger(), &mut rand::rng())
    }

    fn fight(battle: &mut Battle, hero: &mut Hero) {
        for _ in 0..500 {
            if battle.outcome.is_some() {
                return;
            }
            let action = if battle.can_attack(hero) { Action::Attack } else { Action::Advance };
            battle.take_turn(hero, action);
        }
    }

    #[test]
    fn battle_ends_and_winning_drops_loot() {
        let mut rng = rand::rng();
        let mut drops = 0;
        for _ in 0..100 {
            let mut hero = Hero::new(&mut rng);
            let mut battle = Battle::new(&hero, meadow_monster(), Pack::default());
            fight(&mut battle, &mut hero);
            match battle.outcome {
                Some(Outcome::Won) => {
                    assert!(battle.loot.len() <= 1, "a regular monster drops one piece at most");
                    drops += battle.loot.len();
                }
                Some(Outcome::Lost | Outcome::Fled) => assert!(battle.loot.is_empty()),
                None => panic!("battle never ended"),
            }
        }
        assert!((20..=80).contains(&drops), "about half of wins drop loot, got {drops} in 100");
    }

    #[test]
    fn elites_and_bosses_always_drop_rare_or_better() {
        let mut rng = rand::rng();
        for monster in
            [Monster::spawn_elite(&["Goblin"], 0, &mut rng), Monster::spawn_boss("Goblin", "Goblin Chieftain", 0, (0.1, 0.1), &mut rng)]
        {
            let mut hero = Hero::new(&mut rng);
            hero.max_hp = 10_000;
            hero.hp = hero.max_hp;
            let mut battle = Battle::new(&hero, monster, Pack::default());
            fight(&mut battle, &mut hero);
            assert_eq!(battle.outcome, Some(Outcome::Won));
            // The first piece is guaranteed Rare or better. An elite's bonus piece rolls like any other drop.
            assert!(battle.loot.first().is_some_and(|item| item.rarity() >= Rarity::Rare));
        }
    }

    #[test]
    fn starter_hero_usually_beats_the_first_monster() {
        let mut rng = rand::rng();
        let wins = (0..200)
            .filter(|_| {
                let mut hero = Hero::new(&mut rng);
                let mut battle = Battle::new(&hero, meadow_monster(), Pack::default());
                fight(&mut battle, &mut hero);
                battle.outcome == Some(Outcome::Won)
            })
            .count();
        assert!(wins > 150, "starter hero only won {wins}/200");
    }

    #[test]
    fn defending_halves_damage_taken() {
        // Compare average damage over many monster turns with and without guarding.
        let mut rng = rand::rng();
        let mut total = [0u32; 2];
        for (i, defending) in [false, true].into_iter().enumerate() {
            for _ in 0..300 {
                let mut hero = Hero::new(&mut rng);
                hero.max_hp = 10_000;
                hero.hp = 10_000;
                let mut battle = Battle::new(&hero, meadow_monster(), Pack::default());
                battle.distance = 0;
                battle.intent = Intent::Light;
                battle.defending = defending;
                battle.monster_acts(&mut hero, &mut rng);
                total[i] += 10_000 - hero.hp;
            }
        }
        assert!(total[1] < total[0] * 7 / 10);
    }

    /// A fresh battle against a monster that can take a few hits.
    fn sturdy_battle(hero: &mut Hero) -> Battle {
        hero.max_hp = 10_000;
        hero.hp = 10_000;
        let mut battle = Battle::new(hero, meadow_monster(), Pack::default());
        battle.monster.max_hp = 10_000;
        battle.monster.hp = 10_000;
        battle.distance = 0;
        battle
    }

    #[test]
    fn defending_a_light_attack_ripostes() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.intent = Intent::Light;
        battle.defending = true;
        battle.monster_acts(&mut hero, &mut rng);
        assert!(battle.monster.hp < 10_000);
        assert!(!battle.braced);
    }

    #[test]
    fn defending_a_heavy_attack_braces_the_next_strike() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        let normal = battle.strike_power(&hero);
        battle.intent = Intent::Heavy;
        battle.defending = true;
        battle.monster_acts(&mut hero, &mut rng);
        assert!(battle.braced);
        assert_eq!(battle.strike_power(&hero), normal * BRACE_BONUS);

        battle.defending = false;
        battle.intent = Intent::Light;
        battle.take_turn(&mut hero, Action::Attack);
        assert!(!battle.braced, "bracing is used up by the next strike");
    }

    #[test]
    fn draining_monsters_heal_when_they_hit() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        hero.max_hp = 10_000;
        hero.hp = 10_000;
        let mut battle = Battle::new(&hero, Monster::spawn(&["Marsh Leech"], 0, &mut rng), Pack::default());
        battle.distance = 0;
        battle.monster.hp = 1;
        for _ in 0..50 {
            battle.intent = Intent::Light;
            battle.monster_acts(&mut hero, &mut rng);
        }
        assert!(battle.monster.hp > 1, "the leech never drained anything");
        assert!(hero.hp < 10_000);
    }

    #[test]
    fn some_blows_pass_through_ethereal_monsters() {
        let mut rng = rand::rng();
        let hero = Hero::new(&mut rng);
        let mut battle = Battle::new(&hero, Monster::spawn(&["Bog Wraith"], 0, &mut rng), Pack::default());
        battle.monster.max_hp = 1_000_000;
        battle.monster.hp = 1_000_000;
        let landed = (0..400)
            .filter(|_| {
                battle.hero_strike(
                    String::new(),
                    Strike { power: 10.0, accuracy: 100, effectiveness: 1.0, crit_chance: CRIT_CHANCE, kind: HitKind::Melee },
                    &mut rng,
                )
            })
            .count();
        assert!((200..380).contains(&landed), "{landed} of 400 landed");
    }

    #[test]
    fn volatile_monsters_burst_when_they_die_but_never_kill() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        hero.max_hp = 1_000;
        hero.hp = 1_000;
        let mut battle = Battle::new(&hero, Monster::spawn(&["Fire Imp"], 0, &mut rng), Pack::default());
        battle.monster.hp = 0;
        assert!(battle.check_outcome(&mut hero, &mut rng));
        assert_eq!(battle.outcome, Some(Outcome::Won));
        assert_eq!(hero.hp, 1_000 - (16.0 * VOLATILE_BURST).round() as u32);

        // Down to the last few HP, the burst leaves the hero standing.
        let mut battle = Battle::new(&hero, Monster::spawn(&["Fire Imp"], 0, &mut rng), Pack::default());
        hero.hp = 3;
        battle.monster.hp = 0;
        battle.check_outcome(&mut hero, &mut rng);
        assert_eq!((battle.outcome, hero.hp), (Some(Outcome::Won), 1));
    }

    #[test]
    fn guarding_stops_a_potion_theft() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.intent = Intent::Steal;
        battle.defending = true;
        battle.monster_acts(&mut hero, &mut rng);
        assert_eq!(battle.potions, STARTING_POTIONS);

        battle.defending = false;
        battle.monster_acts(&mut hero, &mut rng);
        assert_eq!(battle.potions, STARTING_POTIONS - 1);
    }

    #[test]
    fn scorpion_stings_poison_you_unless_you_guard() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.monster = Monster::spawn(&["Dune Scorpion"], 0, &mut rng);
        battle.intent = Intent::Light;
        // Guarded hits never break the skin.
        for _ in 0..30 {
            battle.defending = true;
            battle.monster_acts(&mut hero, &mut rng);
        }
        assert_eq!(hero.poison, 0);
        // An unguarded hit that lands poisons (try a few in case of misses and dodges).
        battle.defending = false;
        for _ in 0..30 {
            battle.monster_acts(&mut hero, &mut rng);
        }
        assert_eq!(hero.poison, POISON_LENGTH);
        // Poison burns at the end of each turn, and an antidote cures it.
        let hp = hero.hp;
        battle.end_turn(&mut hero, &mut rng);
        assert!(hero.hp < hp && hero.poison == POISON_LENGTH - 1);
        battle.pack.add(Supply::Antidote);
        assert!(battle.can_use(&hero, Supply::Antidote));
        battle.hero_acts(&mut hero, Action::Use(Supply::Antidote), &mut rng);
        assert_eq!(hero.poison, 0);
        assert!(!battle.can_use(&hero, Supply::Antidote), "nothing to cure");
    }

    #[test]
    fn a_burrowed_sandworm_is_out_of_reach_then_erupts() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.monster = Monster::spawn(&["Sandworm"], 0, &mut rng);
        battle.monster.max_hp = 10_000;
        battle.monster.hp = 10_000;
        battle.intent = Intent::Burrow;
        for _ in 0..10 {
            battle.hero_acts(&mut hero, Action::Attack, &mut rng);
        }
        assert_eq!(battle.monster.hp, 10_000, "nothing reaches it underground");
        battle.end_turn(&mut hero, &mut rng);
        assert_eq!(battle.intent, Intent::Erupt, "it always comes back up");

        // Guarding blunts the eruption and braces the next strike, like a heavy attack.
        battle.defending = true;
        battle.monster_acts(&mut hero, &mut rng);
        assert!(battle.braced || hero.hp == hero.max_hp, "braced unless the eruption missed or was dodged");

        // Stepping back out of reach means it erupts where you were standing.
        battle.braced = false;
        battle.defending = false;
        battle.distance = 1;
        let hp = hero.hp;
        battle.monster_acts(&mut hero, &mut rng);
        assert_eq!(hero.hp, hp);
    }

    #[test]
    fn warping_drains_stamina_unless_you_guard() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.monster = Monster::spawn(&["Starspawn"], 0, &mut rng);
        battle.intent = Intent::Warp;
        battle.stamina = MAX_STAMINA;
        battle.defending = true;
        battle.monster_acts(&mut hero, &mut rng);
        assert_eq!(battle.stamina, MAX_STAMINA);
        battle.defending = false;
        battle.braced = true;
        battle.monster_acts(&mut hero, &mut rng);
        assert_eq!(battle.stamina, 0);
        assert!(!battle.braced);
    }

    #[test]
    fn the_heart_moves_through_its_phases_as_it_weakens() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        hero.max_hp = 10_000;
        hero.hp = 10_000;
        let mut battle = Battle::new(&hero, Monster::spawn_heart(0, (1.0, 1.0), &mut rng), Pack::default());
        battle.distance = 0;
        assert_eq!(battle.monster.phase, 1);
        battle.stamina = 0;
        battle.monster.hp = battle.monster.max_hp / 2;
        battle.end_turn(&mut hero, &mut rng);
        assert_eq!(battle.monster.phase, 2);
        assert!(battle.monster.has(Quirk::Venom));
        assert_eq!(battle.stamina, MAX_STAMINA, "a breather between phases");
        battle.monster.hp = battle.monster.max_hp / 5;
        battle.end_turn(&mut hero, &mut rng);
        assert_eq!(battle.monster.phase, 3);
        assert!(battle.monster.has(Quirk::Burrower));
    }

    #[test]
    fn a_sporeling_splits_once_before_it_falls() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.monster = Monster::spawn(&["Sporeling"], 0, &mut rng);
        let (full_hp, xp) = (battle.monster.max_hp, battle.monster.xp);
        battle.monster.hp = 0;
        assert!(!battle.check_outcome(&mut hero, &mut rng), "the fight goes on");
        assert!(battle.monster.split && battle.monster.hp > 0 && battle.monster.max_hp < full_hp);
        assert!(battle.monster.xp > xp, "beating it twice is worth more");
        battle.monster.hp = 0;
        assert!(battle.check_outcome(&mut hero, &mut rng), "the smaller one doesn't split again");
        assert_eq!(battle.outcome, Some(Outcome::Won));
    }

    #[test]
    fn a_mycelid_hex_weakens_unguarded_blows() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.monster = Monster::spawn(&["Mycelid Shaman"], 0, &mut rng);
        let power = battle.strike_power(&hero);
        battle.intent = Intent::Light;
        for _ in 0..30 {
            battle.defending = true;
            battle.monster_acts(&mut hero, &mut rng);
        }
        assert_eq!(battle.hexed, 0, "a guard wards off the hex");
        battle.defending = false;
        for _ in 0..60 {
            battle.monster_acts(&mut hero, &mut rng);
        }
        assert_eq!(battle.hexed, MAX_HEX, "it stacks, but only so far");
        assert!(battle.strike_power(&hero) < power * 0.75);
    }

    #[test]
    fn harpies_dodge_power_attacks_far_more_than_plain_ones() {
        let mut rng = rand::rng();
        let landed = |name: &str, action: Action, rng: &mut rand::rngs::ThreadRng| {
            (0..400)
                .filter(|_| {
                    let mut hero = Hero::new(rng);
                    let mut battle = sturdy_battle(&mut hero);
                    battle.monster = Monster::spawn(&[name], 0, rng);
                    battle.monster.max_hp = 10_000;
                    battle.monster.hp = 10_000;
                    battle.stamina = MAX_STAMINA;
                    battle.intent = Intent::Light;
                    battle.hero_acts(&mut hero, action, rng);
                    battle.monster.hp < 10_000
                })
                .count()
        };
        let (harpy_power, goblin_power) = (landed("Harpy", Action::PowerAttack, &mut rng), landed("Goblin", Action::PowerAttack, &mut rng));
        assert!(harpy_power < goblin_power * 2 / 3, "harpy {harpy_power}, goblin {goblin_power}");
        assert!(landed("Harpy", Action::Attack, &mut rng) > 300, "plain attacks still land");
    }

    #[test]
    fn a_thunderbird_charges_then_strikes_and_a_guard_grounds_it() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.monster = Monster::spawn(&["Thunderbird"], 0, &mut rng);
        battle.intent = Intent::Charge;
        let hp = hero.hp;
        battle.monster_acts(&mut hero, &mut rng);
        assert_eq!(hero.hp, hp, "gathering lightning, not attacking");
        battle.end_turn(&mut hero, &mut rng);
        assert_eq!(battle.intent, Intent::Lightning, "gathered lightning always strikes");
        battle.defending = true;
        battle.monster_acts(&mut hero, &mut rng);
        assert_eq!(hero.hp, hp, "a guard grounds it completely");
        battle.defending = false;
        for _ in 0..10 {
            battle.monster_acts(&mut hero, &mut rng);
        }
        assert!(hero.hp < hp, "unguarded, it hurts");
    }

    #[test]
    fn a_doppelganger_copies_your_strength_and_armor() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        for _ in 0..10 {
            hero.gain_xp(hero.xp_to_next_level());
        }
        let copy = Monster::spawn(&["Doppelganger"], 0, &mut rng);
        let (attack, armor) = (copy.attack, copy.armor);
        let battle = Battle::new(&hero, copy, Pack::default());
        assert!(battle.monster.attack > attack, "a strong hero makes for a strong copy");
        assert_eq!(battle.monster.attack, (hero.stats().attack as f32 * MIMIC_ATTACK).round() as u32);
        assert_eq!(battle.monster.armor, armor.max(hero.stats().protection));
    }

    #[test]
    fn a_struck_wisp_often_blinks_out_of_reach() {
        let mut rng = rand::rng();
        let blinked = (0..300)
            .filter(|_| {
                let mut hero = Hero::new(&mut rng);
                let mut battle = sturdy_battle(&mut hero);
                battle.monster = Monster::spawn(&["Will-o'-Wisp"], 0, &mut rng);
                battle.monster.max_hp = 10_000;
                battle.monster.hp = 10_000;
                battle.hero_acts(&mut hero, Action::Attack, &mut rng);
                battle.distance > 0
            })
            .count();
        assert!((50..200).contains(&blinked), "blinked away {blinked} times in 300");
    }

    #[test]
    fn a_gearwasp_stings_three_times() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.monster = Monster::spawn(&["Gearwasp"], 0, &mut rng);
        battle.intent = Intent::Light;
        let stings = (0..50)
            .map(|_| {
                battle.hits.clear();
                battle.monster_acts(&mut hero, &mut rng);
                battle.hits.iter().filter(|hit| hit.target == Target::Hero).count()
            })
            .max()
            .unwrap_or(0);
        assert_eq!(stings, SWARM_STINGS as usize, "up to three stings a turn");
    }

    #[test]
    fn nothing_gets_through_a_shell() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.monster = Monster::spawn(&["Reefclaw"], 0, &mut rng);
        battle.monster.max_hp = 10_000;
        battle.monster.hp = 10_000;
        battle.intent = Intent::Shell;
        let hp = hero.hp;
        for _ in 0..20 {
            battle.hero_acts(&mut hero, Action::Attack, &mut rng);
        }
        assert_eq!(battle.monster.hp, 10_000);
        battle.monster_acts(&mut hero, &mut rng);
        assert_eq!(hero.hp, hp, "a crab in its shell doesn't attack");

        // Once it comes out, blows land again.
        battle.intent = Intent::Light;
        for _ in 0..20 {
            battle.hero_acts(&mut hero, Action::Attack, &mut rng);
        }
        assert!(battle.monster.hp < 10_000);
    }

    #[test]
    fn a_siren_song_costs_a_turn_unless_you_guard() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.monster = Monster::spawn(&["Siren"], 0, &mut rng);
        battle.monster.max_hp = 10_000;
        battle.monster.hp = 10_000;

        battle.intent = Intent::Song;
        battle.defending = true;
        battle.monster_acts(&mut hero, &mut rng);
        assert!(!battle.entranced, "guarding resists the song");

        battle.defending = false;
        battle.monster_acts(&mut hero, &mut rng);
        assert!(battle.entranced);
        battle.end_turn(&mut hero, &mut rng);
        assert_ne!(battle.intent, Intent::Song, "no second song while the hero is still entranced");
        // The entranced turn passes without the hero acting: no stamina from attacking, no damage dealt.
        let stamina = battle.stamina;
        battle.take_turn(&mut hero, Action::Attack);
        assert!(!battle.entranced);
        assert_eq!(battle.monster.hp, 10_000);
        assert_eq!(battle.stamina, stamina);
    }

    #[test]
    fn power_attack_needs_and_spends_stamina() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.stamina = POWER_ATTACK_COST - 1;
        battle.take_turn(&mut hero, Action::PowerAttack);
        assert_eq!(battle.turn, 0, "power attack without stamina is refused");

        battle.stamina = POWER_ATTACK_COST;
        battle.take_turn(&mut hero, Action::PowerAttack);
        assert_eq!(battle.turn, 1);
        assert_eq!(battle.stamina, 0);
    }

    #[test]
    fn attacking_and_defending_build_stamina_up_to_the_cap() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.stamina = 0;
        battle.take_turn(&mut hero, Action::Attack);
        assert_eq!(battle.stamina, ATTACK_STAMINA_GAIN);
        battle.take_turn(&mut hero, Action::Defend);
        assert_eq!(battle.stamina, ATTACK_STAMINA_GAIN + DEFEND_STAMINA_GAIN);
        for _ in 0..5 {
            battle.take_turn(&mut hero, Action::Defend);
        }
        assert_eq!(battle.stamina, MAX_STAMINA);
    }

    #[test]
    fn a_stunned_monster_loses_its_move() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.intent = Intent::Heavy;
        battle.inflict(Effect::Stun, 10);
        battle.monster_acts(&mut hero, &mut rng);
        assert_eq!(hero.hp, hero.max_hp);
        assert!(!battle.monster.statuses.stunned);
    }

    #[test]
    fn pinning_cancels_a_special_move() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.intent = Intent::Heavy;
        battle.inflict(Effect::Pin, 10);
        assert_eq!(battle.intent, Intent::Light);
        // Still pinned for the next turn's pick.
        battle.end_turn(&mut hero, &mut rng);
        assert_eq!(battle.intent, Intent::Light);
    }

    #[test]
    fn bleeding_damages_at_the_end_of_each_turn() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.inflict(Effect::Bleed, 20);
        let hp = battle.monster.hp;
        for _ in 0..5 {
            battle.end_turn(&mut hero, &mut rng);
        }
        // Three ticks of 6 (30% of 20), plus whatever a regenerating monster might heal (none at 0 wins).
        assert_eq!(hp - battle.monster.hp, 18);
    }

    #[test]
    fn monsters_close_in_before_attacking() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.distance = 2;
        battle.intent = Intent::Advance;
        let stride = battle.monster.stride();
        battle.monster_acts(&mut hero, &mut rng);
        assert_eq!(hero.hp, hero.max_hp, "no attack from a distance");
        assert_eq!(battle.distance, 2 - stride.min(2));
    }

    #[test]
    fn retreating_dodges_a_melee_attack() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.intent = Intent::Heavy;
        battle.stamina = RETREAT_COST;
        battle.take_turn(&mut hero, Action::Retreat);
        assert_eq!(hero.hp, hero.max_hp);
        assert_eq!(battle.stamina, 0);
        assert!(!battle.can_retreat(), "retreating needs stamina");
    }

    #[test]
    fn melee_needs_to_be_adjacent_but_bows_shoot_from_range() {
        use crate::gear::{Quality, Rarity, Weapon};
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.distance = 2;
        let weapon = |kind: &str, range: f32| Weapon {
            name: "x".into(),
            kind: kind.into(),
            hands: 2,
            range,
            attack_speed: 1.0,
            rarity: Rarity::Common,
            quality: Quality::Standard,
        };

        hero.weapon = Some(weapon("Greatsword", 0.0));
        assert!(!battle.can_attack(&hero));
        battle.take_turn(&mut hero, Action::Attack);
        assert_eq!(battle.turn, 0, "melee attack from a distance is refused");

        hero.weapon = Some(weapon("Longbow", 4.0));
        assert!(battle.can_attack(&hero));
        assert!(!battle.point_blank(&hero));
        battle.distance = 0;
        assert!(battle.point_blank(&hero));
    }

    #[test]
    fn hits_are_recorded_even_when_healing_outweighs_them() {
        let mut hero = Hero::new(&mut rand::rng());
        let mut battle = sturdy_battle(&mut hero);
        // A potion heals far more than a light attack deals, so HP goes up overall.
        for _ in 0..20 {
            battle.intent = Intent::Light;
            battle.potions = 1;
            hero.hp = 9_000;
            battle.take_turn(&mut hero, Action::Potion);
            if battle.hits.iter().any(|h| h.target == Target::Hero) {
                assert!(hero.hp > 9_000, "this test needs a turn where healing outweighs the hit");
                return;
            }
        }
        panic!("the monster never landed a hit in 20 turns");
    }

    #[test]
    fn winning_pays_gold() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        // Keep swinging at a 1 HP monster until a hit lands (attacks are 95% accurate).
        while battle.outcome.is_none() {
            battle.monster.hp = 1;
            battle.take_turn(&mut hero, Action::Attack);
        }
        assert_eq!(battle.outcome, Some(Outcome::Won));
        assert!(battle.gold > 0);
    }

    #[test]
    fn supplies_are_used_mid_fight() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.pack = Pack { potions: 0, whetstones: 1, tonics: 1, draughts: 1, antidotes: 0 };
        let normal = battle.strike_power(&hero);

        battle.take_turn(&mut hero, Action::Use(Supply::Whetstone));
        assert_eq!(battle.turn, 1, "using a supply takes the turn");
        assert!(battle.sharpened);
        assert_eq!(battle.strike_power(&hero), normal * WHETSTONE_BONUS);
        assert!(!battle.can_use(&hero, Supply::Whetstone), "none left, and already sharpened");

        battle.take_turn(&mut hero, Action::Use(Supply::IronbarkTonic));
        assert!(battle.fortified);

        battle.stamina = 0;
        battle.take_turn(&mut hero, Action::Use(Supply::StaminaDraught));
        assert_eq!(battle.stamina, MAX_STAMINA);
        assert_eq!(battle.pack, Pack::default());
    }

    #[test]
    fn bought_potions_are_drunk_after_the_free_ones() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.pack.potions = 2;
        battle.potions = 1;
        assert!(battle.take_potion());
        assert_eq!((battle.potions, battle.pack.potions), (0, 2));
        assert!(battle.take_potion());
        assert_eq!(battle.pack.potions, 1);
    }

    #[test]
    fn a_pinned_monster_cannot_advance() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.distance = 2;
        battle.intent = Intent::Advance;
        battle.inflict(Effect::Pin, 10);
        battle.monster_acts(&mut hero, &mut rng);
        assert_eq!(battle.distance, 2);
    }

    #[test]
    fn ambush_starts_in_melee_and_surprise_grants_stamina() {
        let mut rng = rand::rng();
        let hero = Hero::new(&mut rng);
        let mut ambushed = Battle::new(&hero, Monster::spawn(&["Goblin"], 0, &mut rng), Pack::default());
        ambushed.start_ambushed();
        assert_eq!(ambushed.distance, 0);
        assert_ne!(ambushed.intent, Intent::Advance);

        let mut surprised = Battle::new(&hero, Monster::spawn(&["Goblin"], 0, &mut rng), Pack::default());
        let before = surprised.stamina;
        surprised.start_surprised();
        assert_eq!(surprised.stamina, before + 1);
    }

    #[test]
    fn fleeing_scales_with_distance_and_is_blocked_in_the_pit() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = sturdy_battle(&mut hero);
        battle.distance = 0;
        let melee_chance = battle.flee_chance(&hero);
        battle.distance = 2;
        let mid_chance = battle.flee_chance(&hero);
        battle.distance = 3;
        let far_chance = battle.flee_chance(&hero);
        assert!(melee_chance < mid_chance && mid_chance < far_chance);
        assert_eq!(far_chance, 100);

        // At distance 3+, fleeing always escapes immediately without taking damage.
        let hp_before = hero.hp;
        battle.take_turn(&mut hero, Action::Flee);
        assert_eq!(battle.outcome, Some(Outcome::Fled));
        assert_eq!(hero.hp, hp_before);
        assert!(battle.loot.is_empty());

        // In the Pit, fleeing is disallowed.
        let mut arena_battle = sturdy_battle(&mut hero);
        arena_battle.arena = Some(1);
        assert!(!arena_battle.can_flee());
        assert_eq!(arena_battle.flee_chance(&hero), 0);
        arena_battle.take_turn(&mut hero, Action::Flee);
        assert_eq!(arena_battle.outcome, None);
    }

    #[test]
    fn elite_monsters_guarantee_rare_or_better_loot_and_blessings_work() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        hero.grant_blessing(Blessing::Ward);
        let ward_battle = Battle::new(&hero, Monster::spawn_elite(&["Goblin"], 0, &mut rng), Pack::default());
        assert!(ward_battle.braced, "Ward starts battle Braced");

        hero.grant_blessing(Blessing::Wind);
        let wind_battle = Battle::new(&hero, Monster::spawn_elite(&["Goblin"], 0, &mut rng), Pack::default());
        assert_eq!(wind_battle.stamina, STARTING_STAMINA + 1, "Wind grants +1 starting stamina");

        hero.grant_blessing(Blessing::Mending);
        hero.hp = hero.max_hp / 2;
        let mut battle = Battle::new(&hero, Monster::spawn_elite(&["Goblin"], 0, &mut rng), Pack::default());
        battle.monster.hp = 0;
        let hp_before = hero.hp;
        assert!(battle.check_outcome(&mut hero, &mut rng));
        assert_eq!(battle.outcome, Some(Outcome::Won));
        assert!(hero.hp > hp_before, "Mending heals on victory");
        assert!(battle.loot.iter().any(|item| item.rarity() >= Rarity::Rare), "Elite guarantees Rare+ gear");
    }
}
