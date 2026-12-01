use rand::Rng;

use crate::hero::mitigation;

struct Template {
    name: &'static str,
    hp: u32,
    attack: u32,
    armor: f32,
    speed: u32,
    /// The monster only shows up after this many wins.
    min_wins: u32,
    /// XP for beating it (before scaling).
    xp: u32,
    attack_name: &'static str,
    heavy_name: &'static str,
}

const BESTIARY: [Template; 5] = [
    Template { name: "Goblin", hp: 30, attack: 7, armor: 0.0, speed: 12, min_wins: 0, xp: 10, attack_name: "Stab", heavy_name: "Frenzied Stab" },
    Template { name: "Skeleton", hp: 36, attack: 8, armor: 2.0, speed: 9, min_wins: 0, xp: 12, attack_name: "Rusty Slash", heavy_name: "Bone Crush" },
    Template { name: "Dire Wolf", hp: 32, attack: 9, armor: 0.0, speed: 18, min_wins: 1, xp: 15, attack_name: "Bite", heavy_name: "Savage Maul" },
    Template { name: "Orc Brute", hp: 50, attack: 11, armor: 3.0, speed: 7, min_wins: 2, xp: 22, attack_name: "Club", heavy_name: "Overhead Smash" },
    Template { name: "Cave Troll", hp: 70, attack: 13, armor: 4.0, speed: 5, min_wins: 4, xp: 35, attack_name: "Punch", heavy_name: "Boulder Toss" },
];

pub struct Monster {
    pub name: String,
    pub max_hp: u32,
    pub hp: u32,
    pub attack: u32,
    pub armor: f32,
    pub speed: u32,
    /// XP the hero earns for winning.
    pub xp: u32,
    pub attack_name: &'static str,
    pub heavy_name: &'static str,
}

impl Monster {
    /// A random monster that's allowed at this point, a little tougher for every win so far.
    pub fn spawn(wins: u32, rng: &mut impl Rng) -> Self {
        let pool: Vec<&Template> = BESTIARY.iter().filter(|t| t.min_wins <= wins).collect();
        let t = pool[rng.random_range(0..pool.len())];
        let scale = 1.0 + 0.1 * wins as f32;
        let hp = (t.hp as f32 * scale).round() as u32;

        Monster {
            name: t.name.to_string(),
            max_hp: hp,
            hp,
            attack: (t.attack as f32 * scale).round() as u32,
            armor: t.armor,
            speed: t.speed,
            xp: (t.xp as f32 * scale).round() as u32,
            attack_name: t.attack_name,
            heavy_name: t.heavy_name,
        }
    }

    pub fn damage_taken_multiplier(&self) -> f32 {
        mitigation(self.armor)
    }

    pub fn is_defeated(&self) -> bool {
        self.hp == 0
    }

    pub fn take_damage(&mut self, amount: u32) {
        self.hp = self.hp.saturating_sub(amount);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monsters_get_tougher_with_wins() {
        let mut rng = rand::rng();
        let weakest_late = (0..50).map(|_| Monster::spawn(10, &mut rng).attack).min().unwrap();
        let strongest_early = (0..50).map(|_| Monster::spawn(0, &mut rng).attack).max().unwrap();
        assert!(weakest_late > strongest_early);
    }
}
