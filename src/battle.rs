use rand::Rng;

use crate::gear::{Item, CATALOG};
use crate::hero::Hero;
use crate::monster::{Intent, Monster, Quirk};
use crate::status::Effect;

pub const STARTING_POTIONS: u32 = 3;
/// Potions restore this fraction of max HP.
const POTION_HEAL: f32 = 0.35;
const CRIT_CHANCE: f64 = 0.10;
/// Chance of a second piece of loot after a win.
const BONUS_LOOT_CHANCE: f64 = 0.35;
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
/// Each bite of a pounce.
const POUNCE_POWER: f32 = 0.6;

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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Won,
    Lost,
}

pub struct Battle {
    pub monster: Monster,
    pub potions: u32,
    pub turn: u32,
    pub log: Vec<String>,
    pub outcome: Option<Outcome>,
    /// Gear rolled when the battle is won.
    pub loot: Vec<Item>,
    /// What the monster will do this turn. Shown to the player in advance.
    pub intent: Intent,
    /// The hero's next strike gets `BRACE_BONUS`.
    pub braced: bool,
    pub stamina: u32,
    defending: bool,
}

impl Battle {
    pub fn new(hero: &Hero, wins: u32) -> Self {
        let mut rng = rand::rng();
        let monster = Monster::spawn(wins, &mut rng);
        let intent = monster.choose_intent(STARTING_POTIONS, &mut rng);
        let mut battle = Battle {
            log: vec![format!("A {} appears!", monster.name)],
            monster,
            potions: STARTING_POTIONS,
            turn: 0,
            outcome: None,
            loot: Vec::new(),
            intent,
            braced: false,
            stamina: STARTING_STAMINA,
            defending: false,
        };

        // Ranged weapons get a free shot before the fight starts. Longer range hits harder.
        if let Some(weapon) = hero.weapon.as_ref().filter(|w| w.is_ranged()) {
            let effectiveness = battle.monster.weapon_multiplier(Some(weapon));
            let power = hero.stats().attack as f32 * (weapon.range / 8.0) * effectiveness;
            let damage = battle.damage_to_monster(power, &mut rng);
            battle.monster.take_damage(damage);
            battle.log.push(format!(
                "You loose an opening shot with your {} for {damage} damage!{}",
                weapon.kind,
                effectiveness_note(effectiveness)
            ));
            if !battle.check_outcome(hero, &mut rng) {
                battle.try_inflict(hero, 1.0, &mut rng);
            }
        }

        battle
    }

    pub fn can_use_potion(&self, hero: &Hero) -> bool {
        self.potions > 0 && hero.hp < hero.max_hp
    }

    pub fn can_power_attack(&self) -> bool {
        self.stamina >= POWER_ATTACK_COST
    }

    fn gain_stamina(&mut self, amount: u32) {
        self.stamina = (self.stamina + amount).min(MAX_STAMINA);
    }

    /// Power of a normal attack right now, counting weapon effectiveness and bracing.
    pub fn strike_power(&self, hero: &Hero) -> f32 {
        let brace = if self.braced { BRACE_BONUS } else { 1.0 };
        hero.stats().attack as f32 * self.monster.weapon_multiplier(hero.weapon.as_ref()) * brace
    }

    /// Runs one full turn: the hero's action plus the monster's.
    pub fn take_turn(&mut self, hero: &mut Hero, action: Action) {
        let allowed = match action {
            Action::Potion => self.can_use_potion(hero),
            Action::PowerAttack => self.can_power_attack(),
            _ => true,
        };
        if self.outcome.is_some() || !allowed {
            return;
        }

        let mut rng = rand::rng();
        self.turn += 1;
        self.log.push(format!("--- Turn {} ---", self.turn));

        // Defending and potions always go first; otherwise the faster side acts first.
        let hero_speed = hero.stats().speed;
        let hero_first = match action {
            Action::Defend | Action::Potion => true,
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
                let power = self.strike_power(hero);
                if self.braced {
                    self.braced = false;
                    self.log.push("You strike from a braced stance!".to_string());
                }
                let landed = if action == Action::Attack {
                    self.gain_stamina(ATTACK_STAMINA_GAIN);
                    self.hero_strike(format!("You strike with your {weapon_name}."), power, 95, effectiveness, rng)
                } else {
                    self.stamina -= POWER_ATTACK_COST;
                    let message = format!("You wind up a power attack with your {weapon_name}!");
                    let power = power * POWER_ATTACK_MULTIPLIER;
                    self.hero_strike(message, power, POWER_ATTACK_ACCURACY, effectiveness, rng)
                };
                if landed && !self.monster.is_defeated() {
                    let chance_multiplier = if action == Action::PowerAttack { POWER_ATTACK_EFFECT_MULTIPLIER } else { 1.0 };
                    self.try_inflict(hero, chance_multiplier, rng);
                }
            }
            Action::Defend => {
                self.defending = true;
                self.gain_stamina(DEFEND_STAMINA_GAIN);
                self.log.push("You raise your guard.".to_string());
            }
            Action::Potion => {
                self.potions -= 1;
                let healed = hero.heal((hero.max_hp as f32 * POTION_HEAL).round() as u32);
                self.log.push(format!("You drink a potion and restore {healed} HP."));
            }
        }
    }

    /// Returns whether the strike landed.
    fn hero_strike(&mut self, message: String, power: f32, accuracy: u32, effectiveness: f32, rng: &mut impl Rng) -> bool {
        self.log.push(message);
        if rng.random_range(1..=100) > accuracy {
            self.log.push("You miss!".to_string());
            return false;
        }
        let critical = rng.random_bool(CRIT_CHANCE);
        let damage = self.damage_to_monster(if critical { power * 1.5 } else { power }, rng);
        self.monster.take_damage(damage);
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
                // Pinning cancels whatever special move it was winding up.
                self.intent = Intent::Light;
                format!("The {name} is pinned in place and can only make basic attacks!")
            }
        };
        self.log.push(message);
    }

    /// A free counterattack after guarding. Never misses.
    fn riposte(&mut self, hero: &Hero, rng: &mut impl Rng) {
        if hero.is_defeated() || self.monster.is_defeated() {
            return;
        }
        let effectiveness = self.monster.weapon_multiplier(hero.weapon.as_ref());
        let power = hero.stats().attack as f32 * effectiveness * RIPOSTE_POWER;
        let damage = self.damage_to_monster(power, rng);
        self.monster.take_damage(damage);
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
        let power = self.monster.attack_power();

        match self.intent {
            Intent::Light => {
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
            Intent::Steal => {
                if self.defending {
                    self.log.push(format!("The {name} grabs for your potions, but you guard your pack!"));
                    self.riposte(hero, rng);
                } else if self.potions > 0 {
                    self.potions -= 1;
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

        let mut damage = power * rng.random_range(0.85..=1.0) * stats.damage_taken_multiplier();
        if self.defending {
            damage *= if self.intent == Intent::Heavy { HEAVY_GUARD } else { GUARD };
        }
        let damage = damage.round().max(1.0) as u32;
        hero.take_damage(damage);
        self.log.push(if self.defending {
            format!("Your guard holds. You take {damage} damage.")
        } else {
            format!("You take {damage} damage.")
        });
    }

    /// Status effects and monster passives, then pick (and telegraph) the next move.
    fn end_turn(&mut self, hero: &Hero, rng: &mut impl Rng) {
        self.defending = false;
        if self.outcome.is_some() {
            return;
        }

        let bleed = self.monster.statuses.bleed_tick();
        if bleed > 0 {
            self.monster.take_damage(bleed);
            self.log.push(format!("The {} bleeds for {bleed} damage.", self.monster.name));
        }
        self.monster.statuses.tick_down();
        if self.check_outcome(hero, rng) {
            return;
        }

        let monster = &mut self.monster;
        let healed = monster.heal(monster.regen_amount());
        if healed > 0 {
            self.log.push(format!("The {} regenerates {healed} HP.", monster.name));
        }
        if monster.quirk == Quirk::Berserker && !monster.enraged && monster.hp * 2 < monster.max_hp {
            monster.enraged = true;
            self.log.push(format!("The {} flies into a rage!", monster.name));
        }

        self.intent = self.monster.choose_intent(self.potions, rng);
    }

    /// Ends the battle if someone is down. Returns true if it's over.
    fn check_outcome(&mut self, hero: &Hero, rng: &mut impl Rng) -> bool {
        if self.outcome.is_some() {
            return true;
        }
        if hero.is_defeated() {
            self.outcome = Some(Outcome::Lost);
            self.log.push("You collapse...".to_string());
        } else if self.monster.is_defeated() {
            self.outcome = Some(Outcome::Won);
            self.log.push(format!("The {} is defeated! You gain {} XP.", self.monster.name, self.monster.xp));
            self.loot.push(CATALOG.roll_loot(rng));
            if rng.random_bool(BONUS_LOOT_CHANCE) {
                self.loot.push(CATALOG.roll_loot(rng));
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

    fn fight(battle: &mut Battle, hero: &mut Hero) {
        for _ in 0..500 {
            if battle.outcome.is_some() {
                return;
            }
            battle.take_turn(hero, Action::Attack);
        }
    }

    #[test]
    fn battle_ends_and_winning_drops_loot() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let mut battle = Battle::new(&hero, 0);
        fight(&mut battle, &mut hero);

        match battle.outcome {
            Some(Outcome::Won) => assert!(!battle.loot.is_empty()),
            Some(Outcome::Lost) => assert!(battle.loot.is_empty()),
            None => panic!("battle never ended"),
        }
    }

    #[test]
    fn starter_hero_usually_beats_the_first_monster() {
        let mut rng = rand::rng();
        let wins = (0..200)
            .filter(|_| {
                let mut hero = Hero::new(&mut rng);
                let mut battle = Battle::new(&hero, 0);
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
                let mut battle = Battle::new(&hero, 0);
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
        let mut battle = Battle::new(hero, 0);
        battle.monster.max_hp = 10_000;
        battle.monster.hp = 10_000;
        battle.outcome = None;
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
        battle.end_turn(&hero, &mut rng);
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
            battle.end_turn(&hero, &mut rng);
        }
        // Three ticks of 6 (30% of 20), plus whatever a regenerating monster might heal (none at 0 wins).
        assert_eq!(hp - battle.monster.hp, 18);
    }
}
