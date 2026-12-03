//! The Pit: Burrowdeep's arena. The hero fights wave after wave, each a little tougher than the
//! last, for a purse that grows with every wave. Wounds carry over between waves, and nobody dies:
//! a hero who goes down yields and is hauled out with 1 HP. The best wave a hero has ever beaten
//! earns them a title.

use rand::Rng;

use crate::monster::Monster;

/// The Pit's contenders, from the weakest to the strongest.
const ROSTER: [&str; 15] = [
    "Goblin",
    "Skeleton",
    "Dire Wolf",
    "Orc Brute",
    "Reefclaw",
    "Siren",
    "Marsh Leech",
    "Bog Wraith",
    "Cave Troll",
    "Yeti",
    "Ice Wyrm",
    "Fire Imp",
    "Salamander",
    "Dune Scorpion",
    "Sandworm",
];

/// How many of the roster's contenders wave `n` might be: the newest one and the two before it.
const POOL: usize = 3;

/// The titles a hero earns for their best wave, from the highest down.
const TITLES: [(u32, &str); 4] = [(15, "Legend of the Pit"), (10, "Champion of the Pit"), (6, "Pit Veteran"), (3, "Pit Scrapper")];

/// The monster the hero faces in wave `wave` (counting from 1). Each wave brings in the next
/// contender on the roster and is 10% tougher than the one before. Past the end of the roster,
/// the toughest contenders keep coming, tougher every wave.
pub fn contender(wave: u32, rng: &mut impl Rng) -> Monster {
    let top = (wave.max(1) as usize).min(ROSTER.len());
    let pool = &ROSTER[top.saturating_sub(POOL)..top];
    Monster::spawn(pool, wave.saturating_sub(1), rng)
}

/// The purse for beating wave `wave`, on top of the contender's own gold.
pub fn prize(wave: u32) -> u32 {
    15 * wave
}

/// The title for having beaten `best` waves, if it's enough for one.
pub fn title(best: u32) -> Option<&'static str> {
    TITLES.iter().find(|&&(waves, _)| best >= waves).map(|&(_, name)| name)
}

/// The next title to earn after `best` waves, and how many waves it takes.
pub fn next_title(best: u32) -> Option<(u32, &'static str)> {
    TITLES.iter().rev().find(|&&(waves, _)| best < waves).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_contender_is_a_real_monster() {
        let names = crate::monster::names();
        for name in ROSTER {
            assert!(names.contains(&name), "{name} isn't in the bestiary");
        }
    }

    #[test]
    fn waves_get_tougher() {
        let mut rng = rand::rng();
        let first = contender(1, &mut rng);
        assert_eq!(first.name, "Goblin");
        // Past the end of the roster, the same contenders keep coming back tougher.
        let late = contender(30, &mut rng);
        let early = Monster::spawn(&[late.species], 14, &mut rng);
        assert!(late.max_hp > early.max_hp, "{}", late.name);
        for wave in 1..40 {
            let monster = contender(wave, &mut rng);
            let top = (wave as usize).min(ROSTER.len());
            assert!(ROSTER[top.saturating_sub(POOL)..top].contains(&monster.name.as_str()), "wave {wave}: {}", monster.name);
        }
        assert!(prize(5) > prize(4));
    }

    #[test]
    fn titles_follow_the_best_wave() {
        assert_eq!(title(0), None);
        assert_eq!(title(2), None);
        assert_eq!(title(3), Some("Pit Scrapper"));
        assert_eq!(title(9), Some("Pit Veteran"));
        assert_eq!(title(10), Some("Champion of the Pit"));
        assert_eq!(title(99), Some("Legend of the Pit"));
        assert_eq!(next_title(0), Some((3, "Pit Scrapper")));
        assert_eq!(next_title(3), Some((6, "Pit Veteran")));
        assert_eq!(next_title(15), None);
    }
}
