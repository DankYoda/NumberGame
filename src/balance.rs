//! A balance report: simulated fights against every zone's monsters and boss.
//!
//! The simulated hero plays sensibly. They guard against telegraphed big moves, drink a potion
//! when low, and power attack when they have the stamina, and they carry the gear a player has
//! usually found by their level. For each zone the report finds the level where that hero beats
//! the regular monsters 85% of the time, then pits them against the zone's boss at that level and
//! two levels later.
//!
//! It takes a few seconds, so it only runs when asked:
//!
//! ```text
//! cargo test balance_report -- --ignored --nocapture
//! ```

use rand::Rng;

use crate::battle::{Action, Battle, Outcome};
use crate::gear::{Armor, Quality, Rarity};
use crate::hero::Hero;
use crate::monster::{Intent, Monster};
use crate::shop::Pack;
use crate::world::Zone;

/// Fights simulated per win rate.
const FIGHTS: u32 = 400;

/// A hero of `level`, with the gear a player has usually found by then.
pub fn hero_at(level: u32, rng: &mut impl Rng) -> Hero {
    let mut hero = Hero::new(rng);
    for _ in 1..level {
        hero.gain_xp(hero.xp_to_next_level());
    }
    let rarity = match level {
        0..=3 => Rarity::Common,
        4..=6 => Rarity::Uncommon,
        7..=10 => Rarity::Rare,
        11..=14 => Rarity::Legendary,
        _ => Rarity::Mythic,
    };
    let tier = rarity as u8 as f32 + 1.0;
    if let Some(weapon) = hero.weapon.as_mut() {
        weapon.rarity = rarity;
    }
    let medium = |name: &str| Armor {
        name: name.into(),
        class: "medium".into(),
        movement: tier,
        protection: tier,
        rarity,
        quality: Quality::Standard,
    };
    hero.armor = Some(medium("Armor"));
    if level >= 4 {
        hero.helmet = Some(medium("Helmet"));
    }
    hero
}

/// Plays a battle out the way a sensible player would.
pub fn fight_sensibly(battle: &mut Battle, hero: &mut Hero) {
    for _ in 0..300 {
        if battle.outcome.is_some() {
            return;
        }
        let big_move = matches!(
            battle.intent,
            Intent::Heavy
                | Intent::Pounce
                | Intent::Steal
                | Intent::Song
                | Intent::Warp
                | Intent::Erupt
                | Intent::Shell
                | Intent::Burrow
                | Intent::Lightning
        );
        let action = if !battle.can_attack(hero) {
            if battle.can_advance() {
                Action::Advance
            } else {
                Action::Defend
            }
        } else if hero.hp * 100 < hero.max_hp * 35 && battle.can_use_potion(hero) {
            Action::Potion
        } else if big_move {
            Action::Defend
        } else if battle.can_power_attack() {
            Action::PowerAttack
        } else {
            Action::Attack
        };
        battle.take_turn(hero, action);
    }
}

/// How often (in percent) a hero of `level` beats what `spawn` makes.
pub fn win_rate(level: u32, mut spawn: impl FnMut(&mut rand::rngs::ThreadRng) -> Monster) -> u32 {
    let mut rng = rand::rng();
    let wins = (0..FIGHTS)
        .filter(|_| {
            let mut hero = hero_at(level, &mut rng);
            let mut battle = Battle::new(&hero, spawn(&mut rng), Pack::default());
            fight_sensibly(&mut battle, &mut hero);
            battle.outcome == Some(Outcome::Won)
        })
        .count() as u32;
    wins * 100 / FIGHTS
}

/// One zone's line in the report.
pub struct ZoneBalance {
    /// The level where the hero beats the zone's regular monsters 85% of the time.
    pub level: u32,
    /// Win rates against the boss at that level, two levels later, and four levels later.
    pub boss: [u32; 3],
}

/// Works out a zone's line in the report.
pub fn zone_balance(zone: Zone) -> ZoneBalance {
    let level = regulars_level(zone);
    let boss_at = |level| win_rate(level, |rng| zone.boss_monster(rng).expect("every wild zone has a boss"));
    ZoneBalance { level, boss: [boss_at(level), boss_at(level + 2), boss_at(level + 4)] }
}

/// The level where the hero beats `zone`'s regular monsters 85% of the time.
pub fn regulars_level(zone: Zone) -> u32 {
    let (pool, danger) = (zone.monsters(), zone.danger());
    (1..=30).find(|&level| win_rate(level, |rng| Monster::spawn(pool, danger, rng)) >= 85).unwrap_or(30)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Finds the HP multiplier that makes each boss about a 60% fight at its zone's level, keeping
    /// its attack multiplier as it is. A starting point for tuning, not the last word.
    #[test]
    #[ignore = "slow: run with `cargo test balance_tune -- --ignored --nocapture`"]
    fn balance_tune() {
        for zone in Zone::ALL.into_iter().filter(|zone| !zone.monsters().is_empty()) {
            let boss = zone.boss().expect("every wild zone has a boss");
            let level = regulars_level(zone);
            let attack = boss.strength.1;
            let spawn = |hp: f32| {
                move |rng: &mut rand::rngs::ThreadRng| {
                    if boss.is_heart() {
                        Monster::spawn_heart(zone.danger(), (hp, attack), rng)
                    } else {
                        Monster::spawn_boss(boss.species, boss.name, zone.danger(), (hp, attack), rng)
                    }
                }
            };
            // Bisect: more HP, fewer wins.
            let (mut low, mut high) = (0.5_f32, 6.0_f32);
            for _ in 0..7 {
                let mid = (low + high) / 2.0;
                if win_rate(level, spawn(mid)) > 60 {
                    low = mid
                } else {
                    high = mid
                }
            }
            let hp = (low + high) / 2.0;
            println!(
                "{:<22} level {:>2}  attack x{attack:.2}  hp x{hp:.2}  ->  at L {:>3}%  L+2 {:>3}%",
                boss.name,
                level,
                win_rate(level, spawn(hp)),
                win_rate(level + 2, spawn(hp))
            );
        }
    }

    #[test]
    #[ignore = "slow: run with `cargo test balance_report -- --ignored --nocapture`"]
    fn balance_report() {
        println!("{:<18} {:>6} {:>6}  {:<22} {:>6} {:>6} {:>6}", "Zone", "danger", "level", "Boss", "at L", "L+2", "L+4");
        for zone in Zone::ALL.into_iter().filter(|zone| !zone.monsters().is_empty()) {
            let line = zone_balance(zone);
            let boss = zone.boss().expect("every wild zone has a boss");
            println!(
                "{:<18} {:>6} {:>6}  {:<22} {:>5}% {:>5}% {:>5}%",
                zone.name(),
                zone.danger(),
                line.level,
                boss.name,
                line.boss[0],
                line.boss[1],
                line.boss[2]
            );
        }
    }
}
