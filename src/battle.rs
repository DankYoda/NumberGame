use rand::Rng;

use crate::gear::{Item, CATALOG};
use crate::hero::Hero;
use crate::monster::Monster;

pub const STARTING_POTIONS: u32 = 3;
/// Potions restore this fraction of max HP.
const POTION_HEAL: f32 = 0.35;
const CRIT_CHANCE: f64 = 0.10;
/// Chance of a second piece of loot after a win.
const BONUS_LOOT_CHANCE: f64 = 0.35;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Reliable hit with your weapon.
    Attack,
    /// Big hit that often misses.
    PowerAttack,
    /// Take half damage this turn. Always goes first.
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
    defending: bool,
}

impl Battle {
    pub fn new(hero: &Hero, wins: u32) -> Self {
        let mut rng = rand::rng();
        let monster = Monster::spawn(wins, &mut rng);
        let mut battle = Battle {
            log: vec![format!("A {} appears!", monster.name)],
            monster,
            potions: STARTING_POTIONS,
            turn: 0,
            outcome: None,
            loot: Vec::new(),
            defending: false,
        };

        // Ranged weapons get a free shot before the fight starts. Longer range hits harder.
        if let Some(weapon) = hero.weapon.as_ref().filter(|w| w.is_ranged()) {
            let power = hero.stats().attack as f32 * (weapon.range / 8.0);
            let damage = battle.damage_to_monster(power, &mut rng);
            battle.monster.take_damage(damage);
            battle.log.push(format!("You loose an opening shot with your {} for {damage} damage!", weapon.kind));
            battle.check_outcome(hero, &mut rng);
        }

        battle
    }

    pub fn can_use_potion(&self, hero: &Hero) -> bool {
        self.potions > 0 && hero.hp < hero.max_hp
    }

    /// Runs one full turn: the hero's action plus the monster's.
    pub fn take_turn(&mut self, hero: &mut Hero, action: Action) {
        if self.outcome.is_some() || (action == Action::Potion && !self.can_use_potion(hero)) {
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

        self.defending = false;
    }

    fn hero_acts(&mut self, hero: &mut Hero, action: Action, rng: &mut impl Rng) {
        let weapon_name = hero.weapon.as_ref().map_or("fists".to_string(), |w| w.kind.to_lowercase());
        let attack = hero.stats().attack as f32;

        match action {
            Action::Attack => self.hero_strike(format!("You strike with your {weapon_name}."), attack, 95, rng),
            Action::PowerAttack => {
                self.hero_strike(format!("You wind up a power attack with your {weapon_name}!"), attack * 1.6, 70, rng)
            }
            Action::Defend => {
                self.defending = true;
                self.log.push("You raise your guard.".to_string());
            }
            Action::Potion => {
                self.potions -= 1;
                let healed = hero.heal((hero.max_hp as f32 * POTION_HEAL).round() as u32);
                self.log.push(format!("You drink a potion and restore {healed} HP."));
            }
        }
    }

    fn hero_strike(&mut self, message: String, power: f32, accuracy: u32, rng: &mut impl Rng) {
        self.log.push(message);
        if rng.random_range(1..=100) > accuracy {
            self.log.push("You miss!".to_string());
            return;
        }
        let critical = rng.random_bool(CRIT_CHANCE);
        let damage = self.damage_to_monster(if critical { power * 1.5 } else { power }, rng);
        self.monster.take_damage(damage);
        if critical {
            self.log.push("A critical hit!".to_string());
        }
        self.log.push(format!("The {} takes {damage} damage.", self.monster.name));
    }

    fn damage_to_monster(&self, power: f32, rng: &mut impl Rng) -> u32 {
        let roll = rng.random_range(0.85..=1.0);
        (power * roll * self.monster.damage_taken_multiplier()).round().max(1.0) as u32
    }

    fn monster_acts(&mut self, hero: &mut Hero, rng: &mut impl Rng) {
        let stats = hero.stats();
        // Monsters sometimes go for a big, less accurate hit.
        let (move_name, power, accuracy) = if rng.random_bool(0.25) {
            (self.monster.heavy_name, self.monster.attack as f32 * 1.5, 75)
        } else {
            (self.monster.attack_name, self.monster.attack as f32, 95)
        };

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
            damage *= 0.5;
        }
        let damage = damage.round().max(1.0) as u32;
        hero.take_damage(damage);
        self.log.push(if self.defending {
            format!("Your guard holds. You take {damage} damage.")
        } else {
            format!("You take {damage} damage.")
        });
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
                battle.defending = defending;
                battle.monster_acts(&mut hero, &mut rng);
                total[i] += 10_000 - hero.hp;
            }
        }
        assert!(total[1] < total[0] * 7 / 10);
    }
}
