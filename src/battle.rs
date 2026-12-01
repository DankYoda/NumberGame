use rand::Rng;

use crate::creature::{roster, Creature};
use crate::moves::{Move, STRUGGLE};

pub const POTION_HEAL: u32 = 20;
pub const STARTING_POTIONS: u32 = 3;

#[derive(Debug, Clone, Copy)]
pub enum Action {
    UseMove(usize),
    Struggle,
    Potion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Player,
    Enemy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Won,
    Lost,
}

pub struct Battle {
    pub player: Creature,
    pub enemy: Creature,
    pub potions: u32,
    pub turn: u32,
    pub log: Vec<String>,
    pub outcome: Option<Outcome>,
}

impl Battle {
    pub fn new(player_index: usize) -> Self {
        let mut rng = rand::rng();
        let roster = roster();

        // Pick a random opponent that isn't the same creature as the player's.
        let mut enemy_index = rng.random_range(0..roster.len() - 1);
        if enemy_index >= player_index {
            enemy_index += 1;
        }

        let player = roster[player_index].clone();
        let mut enemy = roster[enemy_index].clone();
        enemy.name = format!("Wild {}", enemy.name);

        let log = vec![
            format!("A {} appeared!", enemy.name),
            format!("Go, {}!", player.name),
        ];

        Self { player, enemy, potions: STARTING_POTIONS, turn: 0, log, outcome: None }
    }

    /// Whether the player is allowed to heal right now.
    pub fn can_use_potion(&self) -> bool {
        self.potions > 0 && self.player.hp < self.player.max_hp
    }

    /// Runs one full turn: the player's chosen action plus the enemy's response.
    pub fn take_turn(&mut self, player_action: Action) {
        if self.outcome.is_some() || !self.is_valid(player_action) {
            return;
        }

        let mut rng = rand::rng();
        self.turn += 1;
        self.log.push(format!("--- Turn {} ---", self.turn));

        let enemy_action = self.choose_enemy_action();

        // Items always go first; otherwise the faster creature acts first (ties are a coin flip).
        let player_first = match player_action {
            Action::Potion => true,
            _ => match self.player.speed.cmp(&self.enemy.speed) {
                std::cmp::Ordering::Greater => true,
                std::cmp::Ordering::Less => false,
                std::cmp::Ordering::Equal => rng.random_bool(0.5),
            },
        };

        let order = if player_first {
            [(Side::Player, player_action), (Side::Enemy, enemy_action)]
        } else {
            [(Side::Enemy, enemy_action), (Side::Player, player_action)]
        };

        for (side, action) in order {
            self.perform(side, action, &mut rng);

            if let Some(outcome) = self.check_outcome() {
                self.outcome = Some(outcome);
                self.log.push(match outcome {
                    Outcome::Won => "You won the battle!".to_string(),
                    Outcome::Lost => "You lost the battle...".to_string(),
                });
                break;
            }
        }
    }

    fn is_valid(&self, action: Action) -> bool {
        match action {
            Action::UseMove(i) => self.player.moves.get(i).is_some_and(|slot| slot.pp > 0),
            Action::Struggle => self.player.usable_moves().is_empty(),
            Action::Potion => self.can_use_potion(),
        }
    }

    fn perform(&mut self, side: Side, action: Action, rng: &mut impl Rng) {
        // Borrow the two creatures as attacker/defender depending on whose action this is.
        let (attacker, defender) = match side {
            Side::Player => (&mut self.player, &mut self.enemy),
            Side::Enemy => (&mut self.enemy, &mut self.player),
        };

        match action {
            Action::Potion => {
                self.potions -= 1;
                let healed = attacker.heal(POTION_HEAL);
                self.log.push(format!("{} drank a Potion and restored {healed} HP!", attacker.name));
            }
            Action::UseMove(i) => {
                attacker.moves[i].pp -= 1;
                let mv = attacker.moves[i].mv;
                attack(attacker, defender, mv, &mut self.log, rng);
            }
            Action::Struggle => {
                self.log.push(format!("{} has no moves left!", attacker.name));
                let damage = attack(attacker, defender, STRUGGLE, &mut self.log, rng);
                let recoil = (damage / 4).max(1);
                attacker.take_damage(recoil);
                self.log.push(format!("{} is hit with {recoil} recoil damage!", attacker.name));
                if attacker.is_fainted() {
                    self.log.push(format!("{} fainted!", attacker.name));
                }
            }
        }
    }

    /// Simple AI: usually picks the move with the best expected damage, sometimes picks randomly.
    fn choose_enemy_action(&self) -> Action {
        let mut rng = rand::rng();
        let usable = self.enemy.usable_moves();
        if usable.is_empty() {
            return Action::Struggle;
        }

        if rng.random_bool(0.3) {
            return Action::UseMove(usable[rng.random_range(0..usable.len())]);
        }

        let expected_damage = |i: &usize| {
            let mv = self.enemy.moves[*i].mv;
            let stab = if mv.element == self.enemy.element { 1.5 } else { 1.0 };
            mv.power as f32 * (mv.accuracy as f32 / 100.0) * stab * mv.element.effectiveness(self.player.element)
        };

        let best = usable
            .iter()
            .max_by(|a, b| expected_damage(a).total_cmp(&expected_damage(b)))
            .copied()
            .unwrap_or(usable[0]);
        Action::UseMove(best)
    }

    fn check_outcome(&self) -> Option<Outcome> {
        if self.player.is_fainted() {
            Some(Outcome::Lost)
        } else if self.enemy.is_fainted() {
            Some(Outcome::Won)
        } else {
            None
        }
    }
}

/// Damage formula, loosely modeled on classic monster-battler games.
pub fn calculate_damage(attacker: &Creature, defender: &Creature, mv: Move, critical: bool, roll: f32) -> u32 {
    let level_factor = 2.0 * attacker.level as f32 / 5.0 + 2.0;
    let base = level_factor * mv.power as f32 * attacker.attack as f32 / defender.defense as f32 / 50.0 + 2.0;
    let stab = if mv.element == attacker.element { 1.5 } else { 1.0 }; // "same type attack bonus"
    let effectiveness = mv.element.effectiveness(defender.element);
    let crit = if critical { 1.5 } else { 1.0 };

    (base * stab * effectiveness * crit * roll).round().max(1.0) as u32
}

/// Performs an attack, writes what happened to the log, and returns the damage dealt.
fn attack(attacker: &Creature, defender: &mut Creature, mv: Move, log: &mut Vec<String>, rng: &mut impl Rng) -> u32 {
    log.push(format!("{} used {}!", attacker.name, mv.name));

    if rng.random_range(1..=100) > mv.accuracy {
        log.push("But it missed!".to_string());
        return 0;
    }

    let critical = rng.random_bool(1.0 / 16.0);
    let roll = rng.random_range(0.85..=1.0);
    let damage = calculate_damage(attacker, defender, mv, critical, roll);
    defender.take_damage(damage);

    if critical {
        log.push("A critical hit!".to_string());
    }
    let effectiveness = mv.element.effectiveness(defender.element);
    if effectiveness > 1.0 {
        log.push("It's super effective!".to_string());
    } else if effectiveness < 1.0 {
        log.push("It's not very effective...".to_string());
    }
    log.push(format!("{} took {damage} damage.", defender.name));
    if defender.is_fainted() {
        log.push(format!("{} fainted!", defender.name));
    }

    damage
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moves::EMBER;

    #[test]
    fn super_effective_hits_harder() {
        let r = roster();
        let (fire, water, grass) = (&r[0], &r[1], &r[2]);
        let vs_grass = calculate_damage(fire, grass, EMBER, false, 1.0);
        let vs_water = calculate_damage(fire, water, EMBER, false, 1.0);
        assert!(vs_grass > vs_water);
    }

    #[test]
    fn battle_ends_when_someone_faints() {
        let mut battle = Battle::new(0);
        for _ in 0..200 {
            if battle.outcome.is_some() {
                break;
            }
            let action = match battle.player.usable_moves().first() {
                Some(&i) => Action::UseMove(i),
                None => Action::Struggle,
            };
            battle.take_turn(action);
        }
        assert!(battle.outcome.is_some());
    }
}
