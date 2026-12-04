use rand::Rng;

use crate::gear::Weapon;
use crate::hero::mitigation;
use crate::status::Statuses;

/// Extra damage an enraged monster deals.
const ENRAGE_DAMAGE: f32 = 1.3;
/// Fraction of max HP a regenerating monster heals each turn.
const REGEN_FRACTION: f32 = 0.03;
/// Fraction of the damage it deals that a draining monster heals.
pub const DRAIN_FRACTION: f32 = 0.5;
/// Chance the hero's strike passes straight through an ethereal monster.
pub const ETHEREAL_DODGE: f64 = 0.25;
/// How much a frost-scaled monster takes from normal strikes, and from power attacks.
const FROSTSCALE_STRIKE: f32 = 0.75;
const FROSTSCALE_POWER: f32 = 1.5;
/// Chance a shellbound monster pulls into its shell instead of attacking.
const SHELL_CHANCE: f64 = 0.3;
/// Chance a luring monster sings instead of attacking.
const SONG_CHANCE: f64 = 0.3;
/// Chance a burrowing monster dives underground, to erupt the turn after.
const BURROW_CHANCE: f64 = 0.3;
/// Chance a warping monster bends the stars around the hero instead of attacking.
const WARP_CHANCE: f64 = 0.3;
/// Chance a thunderbird starts gathering lightning instead of attacking.
const CHARGE_CHANCE: f64 = 0.3;
/// A mini boss next to an ordinary monster of its kind.
const BOSS_ARMOR: f32 = 1.0;
const BOSS_REWARD: u32 = 4;
/// A shimmering Rare Elite roamer next to an ordinary monster of its kind.
const ELITE_HP: f32 = 1.6;
const ELITE_ATTACK: f32 = 1.15;
const ELITE_ARMOR: f32 = 1.0;
const ELITE_REWARD: f32 = 2.5;
/// The final boss, who waits in the heart of Starfall Crater.
pub const HEART: &str = "The Crater's Heart";
/// How hard a volatile monster bursts when it dies, as a multiple of its attack.
pub const VOLATILE_BURST: f32 = 0.8;

/// What makes each monster fight differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quirk {
    /// Tries to steal your potions.
    Thief,
    /// Weak to blunt weapons, resists blades and arrows.
    Brittle,
    /// Can pounce for two quick bites.
    Pouncer,
    /// Enrages below half HP.
    Berserker,
    /// Heals a little every turn.
    Regenerates,
    /// Heals by draining the hero.
    Drains,
    /// Some strikes pass straight through it.
    Ethereal,
    /// Shrugs off normal strikes, but power attacks crack its scales.
    Frostscaled,
    /// Bursts into flame when it dies, burning the hero.
    Volatile,
    /// Sometimes pulls into its shell for a turn, and nothing gets through.
    Shellbound,
    /// Sometimes sings, and a hero who doesn't guard against it loses their next turn.
    Lure,
    /// Its hits poison the hero, unless they guard. The poison keeps hurting after the fight.
    Venom,
    /// Sometimes burrows out of reach for a turn, then erupts beneath the hero.
    Burrower,
    /// Sometimes bends the stars around the hero, draining their stamina unless they guard.
    Warp,
    /// Splits in two when it dies: a smaller one carries on the fight.
    Splits,
    /// Each unguarded hit hexes the hero, weakening their blows for the rest of the fight.
    Hex,
    /// So quick on the wing that power attacks often miss.
    Evasive,
    /// Sometimes gathers lightning for a turn, then strikes with it the next.
    Charging,
    /// Blinks out of reach when struck, and across the map when it wanders.
    Blink,
    /// Takes on the hero's own strength and armor when the fight begins.
    Mimic,
    /// Its ordinary attack is a swarm of weak stings rather than one blow.
    Swarm,
}

impl Quirk {
    pub fn description(self) -> &'static str {
        match self {
            Quirk::Thief => "Sneaky: tries to steal your potions",
            Quirk::Brittle => "Brittle: weak to hammers and fists, resists blades and arrows",
            Quirk::Pouncer => "Hunter: can pounce for two bites",
            Quirk::Berserker => "Berserker: enrages when badly hurt",
            Quirk::Regenerates => "Regenerates HP every turn",
            Quirk::Drains => "Bloodsucker: heals by half the damage it deals",
            Quirk::Ethereal => "Ethereal: a quarter of your blows pass straight through it",
            Quirk::Frostscaled => "Frost-scaled: normal strikes glance off, but Power Attacks crack its scales",
            Quirk::Volatile => "Volatile: bursts into flame when it dies, burning you",
            Quirk::Shellbound => "Shelled: sometimes hides in its shell, and blows can't touch it",
            Quirk::Lure => "Siren song: Defend against it, or lose your next turn",
            Quirk::Venom => "Venomous: its hits poison you unless you Defend",
            Quirk::Burrower => "Burrower: dives out of reach, then erupts beneath you",
            Quirk::Warp => "Starwarped: drains your stamina unless you Defend",
            Quirk::Splits => "Splits: a smaller one bursts out when it falls",
            Quirk::Hex => "Hexer: its hits weaken your blows unless you Defend",
            Quirk::Evasive => "Evasive: Power Attacks often miss it",
            Quirk::Charging => "Stormcaller: gathers lightning, then strikes. Defend to ground it",
            Quirk::Blink => "Flickering: often blinks out of reach when struck",
            Quirk::Mimic => "Mirror-born: fights with a copy of your own strength and armor",
            Quirk::Swarm => "Swarming: stings three times at once, so armor counts",
        }
    }
}

/// The move a monster has telegraphed for its next turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    /// Closing the distance. Monsters can only attack in melee.
    Advance,
    Light,
    Heavy,
    Steal,
    Pounce,
    /// Pulls into its shell: it doesn't attack, and takes no damage this turn.
    Shell,
    /// Sings: unless the hero guards, they lose their next turn.
    Song,
    /// Dives underground: it doesn't attack, and takes no damage this turn. It erupts next turn.
    Burrow,
    /// Bursts up from underground: a heavy attack.
    Erupt,
    /// Bends the stars: unless the hero guards, their stamina drains away.
    Warp,
    /// Gathers lightning: it doesn't attack this turn, but strikes with it the next.
    Charge,
    /// Strikes with gathered lightning: a huge hit that a guard grounds completely.
    Lightning,
}

/// A kind of monster, before any zone makes it tougher.
pub struct Template {
    pub name: &'static str,
    pub hp: u32,
    pub attack: u32,
    pub armor: f32,
    pub speed: u32,
    /// XP for beating it (before scaling).
    pub xp: u32,
    /// Gold for beating it (before scaling).
    pub gold: u32,
    pub attack_name: &'static str,
    pub heavy_name: &'static str,
    pub quirk: Quirk,
}

/// Every kind of monster in Eldmere, roughly from the weakest to the strongest.
pub fn bestiary() -> &'static [Template] {
    &BESTIARY
}

// One monster per row, so they're easy to compare at a glance.
#[rustfmt::skip]
const BESTIARY: [Template; 26] = [
    Template { name: "Goblin", hp: 30, attack: 7, armor: 0.0, speed: 12, xp: 10, gold: 12, attack_name: "Stab", heavy_name: "Frenzied Stab", quirk: Quirk::Thief },
    Template { name: "Skeleton", hp: 36, attack: 8, armor: 2.0, speed: 9, xp: 12, gold: 8, attack_name: "Rusty Slash", heavy_name: "Bone Crush", quirk: Quirk::Brittle },
    Template { name: "Dire Wolf", hp: 32, attack: 9, armor: 0.0, speed: 18, xp: 15, gold: 10, attack_name: "Bite", heavy_name: "Savage Maul", quirk: Quirk::Pouncer },
    Template { name: "Orc Brute", hp: 50, attack: 11, armor: 3.0, speed: 7, xp: 22, gold: 16, attack_name: "Club", heavy_name: "Overhead Smash", quirk: Quirk::Berserker },
    Template { name: "Sporeling", hp: 34, attack: 9, armor: 1.0, speed: 10, xp: 18, gold: 12, attack_name: "Spore Puff", heavy_name: "Spore Burst", quirk: Quirk::Splits },
    Template { name: "Mycelid Shaman", hp: 40, attack: 10, armor: 2.0, speed: 9, xp: 22, gold: 16, attack_name: "Staff Rap", heavy_name: "Rot Curse", quirk: Quirk::Hex },
    Template { name: "Cave Troll", hp: 60, attack: 12, armor: 4.0, speed: 5, xp: 35, gold: 25, attack_name: "Punch", heavy_name: "Boulder Toss", quirk: Quirk::Regenerates },
    Template { name: "Marsh Leech", hp: 40, attack: 9, armor: 1.0, speed: 8, xp: 24, gold: 14, attack_name: "Latch", heavy_name: "Deep Drain", quirk: Quirk::Drains },
    Template { name: "Bog Wraith", hp: 34, attack: 11, armor: 0.0, speed: 14, xp: 28, gold: 18, attack_name: "Chill Touch", heavy_name: "Drowning Wail", quirk: Quirk::Ethereal },
    Template { name: "Harpy", hp: 50, attack: 14, armor: 1.0, speed: 17, xp: 42, gold: 32, attack_name: "Talon Rake", heavy_name: "Dive", quirk: Quirk::Evasive },
    Template { name: "Thunderbird", hp: 72, attack: 15, armor: 2.0, speed: 11, xp: 48, gold: 36, attack_name: "Peck", heavy_name: "Wing Buffet", quirk: Quirk::Charging },
    Template { name: "Will-o'-Wisp", hp: 44, attack: 12, armor: 0.0, speed: 18, xp: 34, gold: 26, attack_name: "Flicker Burn", heavy_name: "Wisp Flare", quirk: Quirk::Blink },
    Template { name: "Doppelganger", hp: 60, attack: 12, armor: 2.0, speed: 12, xp: 40, gold: 30, attack_name: "Mirror Strike", heavy_name: "Mirror Flurry", quirk: Quirk::Mimic },
    Template { name: "Yeti", hp: 70, attack: 13, armor: 2.0, speed: 9, xp: 40, gold: 30, attack_name: "Maul", heavy_name: "Avalanche Slam", quirk: Quirk::Berserker },
    Template { name: "Ice Wyrm", hp: 56, attack: 14, armor: 5.0, speed: 11, xp: 45, gold: 34, attack_name: "Frost Bite", heavy_name: "Frost Breath", quirk: Quirk::Frostscaled },
    Template { name: "Fire Imp", hp: 48, attack: 16, armor: 1.0, speed: 16, xp: 50, gold: 40, attack_name: "Firebolt", heavy_name: "Inferno Burst", quirk: Quirk::Volatile },
    Template { name: "Reefclaw", hp: 46, attack: 9, armor: 4.0, speed: 6, xp: 20, gold: 16, attack_name: "Pinch", heavy_name: "Crushing Claw", quirk: Quirk::Shellbound },
    Template { name: "Siren", hp: 34, attack: 10, armor: 0.0, speed: 15, xp: 22, gold: 18, attack_name: "Tidal Lash", heavy_name: "Riptide", quirk: Quirk::Lure },
    Template { name: "Dune Scorpion", hp: 54, attack: 14, armor: 3.0, speed: 13, xp: 58, gold: 44, attack_name: "Pincer", heavy_name: "Venom Sting", quirk: Quirk::Venom },
    Template { name: "Sandworm", hp: 90, attack: 16, armor: 2.0, speed: 7, xp: 64, gold: 48, attack_name: "Bite", heavy_name: "Thrash", quirk: Quirk::Burrower },
    Template { name: "Starspawn", hp: 70, attack: 18, armor: 1.0, speed: 15, xp: 80, gold: 60, attack_name: "Starbite", heavy_name: "Nova", quirk: Quirk::Warp },
    Template { name: "Crater Golem", hp: 100, attack: 18, armor: 4.0, speed: 5, xp: 90, gold: 66, attack_name: "Slam", heavy_name: "Meteor Fist", quirk: Quirk::Berserker },
    Template { name: HEART, hp: 160, attack: 18, armor: 4.0, speed: 10, xp: 400, gold: 400, attack_name: "Starlash", heavy_name: "Collapse", quirk: Quirk::Shellbound },
    Template { name: "Brass Sentinel", hp: 80, attack: 15, armor: 7.0, speed: 6, xp: 60, gold: 46, attack_name: "Piston Punch", heavy_name: "Overload Slam", quirk: Quirk::Brittle },
    Template { name: "Gearwasp", hp: 46, attack: 13, armor: 2.0, speed: 19, xp: 54, gold: 40, attack_name: "Sting", heavy_name: "Stinging Swarm", quirk: Quirk::Swarm },
    Template { name: "Salamander", hp: 80, attack: 15, armor: 4.0, speed: 8, xp: 55, gold: 42, attack_name: "Searing Bite", heavy_name: "Tail Lash", quirk: Quirk::Regenerates },
];

/// Every monster's name, in bestiary order.
#[cfg(test)]
pub fn names() -> Vec<&'static str> {
    BESTIARY.iter().map(|t| t.name).collect()
}

pub struct Monster {
    pub name: String,
    /// Which bestiary monster it is. Usually the same as `name`, but a mini boss has a name of its own.
    pub species: &'static str,
    pub max_hp: u32,
    pub hp: u32,
    pub attack: u32,
    pub armor: f32,
    pub speed: u32,
    /// XP the hero earns for winning.
    pub xp: u32,
    /// Average gold the hero earns for winning.
    pub gold: u32,
    pub attack_name: &'static str,
    pub heavy_name: &'static str,
    pub quirk: Quirk,
    /// More quirks on top of `quirk`. Only The Crater's Heart has any.
    pub extra: Vec<Quirk>,
    pub enraged: bool,
    /// Bleed, stun, etc. from the hero's weapon.
    pub statuses: Statuses,
    /// A zone's mini boss, wearing a crown.
    pub boss: bool,
    /// A shimmering Rare Elite roamer: tougher, with guaranteed Rare+ loot.
    pub elite: bool,
    /// Which of its three phases The Crater's Heart is in; 0 for every other monster.
    pub phase: u8,
    /// How dangerous the place it was found is, which decides how good its loot is.
    pub danger: u32,
    /// A splitting monster that has already split once, so this is the smaller one.
    pub split: bool,
}

impl Monster {
    /// A random monster from `pool` (bestiary names), 10% tougher for every point of `danger`.
    pub fn spawn(pool: &[&str], danger: u32, rng: &mut impl Rng) -> Self {
        let name = pool[rng.random_range(0..pool.len())];
        let t = BESTIARY.iter().find(|t| t.name == name).unwrap_or_else(|| panic!("no monster named {name}"));
        let scale = 1.0 + 0.1 * danger as f32;
        let hp = (t.hp as f32 * scale).round() as u32;

        Monster {
            name: t.name.to_string(),
            species: t.name,
            max_hp: hp,
            hp,
            attack: (t.attack as f32 * scale).round() as u32,
            armor: t.armor,
            speed: t.speed,
            xp: (t.xp as f32 * scale).round() as u32,
            gold: (t.gold as f32 * scale).round() as u32,
            attack_name: t.attack_name,
            heavy_name: t.heavy_name,
            quirk: t.quirk,
            extra: Vec::new(),
            enraged: false,
            boss: false,
            elite: false,
            phase: 0,
            danger,
            split: false,
            statuses: Statuses::default(),
        }
    }

    /// A shimmering Rare Elite variant of a zone monster: tougher and guaranteed Rare+ loot.
    pub fn spawn_elite(pool: &[&str], danger: u32, rng: &mut impl Rng) -> Self {
        let mut elite = Monster::spawn(pool, danger, rng);
        elite.name = format!("Elite {}", elite.species);
        elite.max_hp = (elite.max_hp as f32 * ELITE_HP).round() as u32;
        elite.hp = elite.max_hp;
        elite.attack = (elite.attack as f32 * ELITE_ATTACK).round() as u32;
        elite.armor += ELITE_ARMOR;
        elite.xp = (elite.xp as f32 * ELITE_REWARD).round() as u32;
        elite.gold = (elite.gold as f32 * ELITE_REWARD).round() as u32;
        elite.elite = true;
        elite
    }

    /// A zone's mini boss: a `species` monster named `name`, far tougher than the usual kind, and
    /// far more rewarding.
    /// `hp` and `attack` say how many times tougher it is than the usual kind.
    pub fn spawn_boss(species: &str, name: &str, danger: u32, (hp, attack): (f32, f32), rng: &mut impl Rng) -> Self {
        let mut boss = Monster::spawn(&[species], danger, rng);
        boss.name = name.to_string();
        boss.max_hp = (boss.max_hp as f32 * hp).round() as u32;
        boss.hp = boss.max_hp;
        boss.attack = (boss.attack as f32 * attack).round() as u32;
        boss.armor += BOSS_ARMOR;
        boss.xp *= BOSS_REWARD;
        boss.gold *= BOSS_REWARD;
        boss.boss = true;
        boss
    }

    /// The Crater's Heart, at the start of its first phase.
    /// `hp` and `attack` scale it, like a mini boss's.
    pub fn spawn_heart(danger: u32, (hp, attack): (f32, f32), rng: &mut impl Rng) -> Self {
        let mut heart = Monster::spawn(&[HEART], danger, rng);
        heart.max_hp = (heart.max_hp as f32 * hp).round() as u32;
        heart.hp = heart.max_hp;
        heart.attack = (heart.attack as f32 * attack).round() as u32;
        heart.enter_phase(1);
        heart
    }

    /// Which phase The Crater's Heart should be in at its current HP: the first above two thirds,
    /// the second down to one third, then the third.
    pub fn phase_for_hp(&self) -> u8 {
        if self.hp * 3 > self.max_hp * 2 {
            1
        } else if self.hp * 3 > self.max_hp {
            2
        } else {
            3
        }
    }

    /// Switches The Crater's Heart to `phase`, with that phase's quirks. Each phase borrows tricks
    /// from monsters met out in the world: shells first, then songs and venom, then a burrowing,
    /// regenerating rage.
    pub fn enter_phase(&mut self, phase: u8) {
        self.phase = phase;
        (self.quirk, self.extra) = match phase {
            1 => (Quirk::Shellbound, Vec::new()),
            2 => (Quirk::Lure, vec![Quirk::Venom]),
            _ => (Quirk::Burrower, vec![Quirk::Berserker, Quirk::Regenerates]),
        };
    }

    /// Whether it has `quirk`, as its own or as an extra one.
    pub fn has(&self, quirk: Quirk) -> bool {
        self.quirk == quirk || self.extra.contains(&quirk)
    }

    /// What makes it fight differently, all in one line.
    pub fn quirk_summary(&self) -> String {
        let quirks: Vec<&str> = std::iter::once(self.quirk).chain(self.extra.iter().copied()).map(Quirk::description).collect();
        let quirks = quirks.join(" · ");
        if self.phase > 0 {
            format!("Phase {} of 3 · {quirks}", self.phase)
        } else {
            quirks
        }
    }

    /// Gold dropped on defeat: its average, give or take 25%.
    pub fn roll_gold(&self, rng: &mut impl Rng) -> u32 {
        (self.gold as f32 * rng.random_range(0.75..=1.25)).round().max(1.0) as u32
    }

    /// Picks the next move. `potions` is how many the hero has left to steal; `distance` is how far
    /// away the hero is.
    pub fn choose_intent(&self, potions: u32, distance: u32, rng: &mut impl Rng) -> Intent {
        if distance > 0 {
            return Intent::Advance;
        }
        if self.statuses.pinned > 0 {
            return Intent::Light;
        }
        let specials = [
            (Quirk::Thief, potions > 0, 0.2, Intent::Steal),
            (Quirk::Pouncer, true, 0.25, Intent::Pounce),
            (Quirk::Shellbound, true, SHELL_CHANCE, Intent::Shell),
            (Quirk::Lure, true, SONG_CHANCE, Intent::Song),
            (Quirk::Burrower, true, BURROW_CHANCE, Intent::Burrow),
            (Quirk::Warp, true, WARP_CHANCE, Intent::Warp),
            (Quirk::Charging, true, CHARGE_CHANCE, Intent::Charge),
        ];
        for (quirk, possible, chance, intent) in specials {
            if possible && self.has(quirk) && rng.random_bool(chance) {
                return intent;
            }
        }
        let heavy_chance = if self.enraged { 0.5 } else { 0.25 };
        if rng.random_bool(heavy_chance) {
            Intent::Heavy
        } else {
            Intent::Light
        }
    }

    /// The warning shown to the player before the monster acts.
    pub fn telegraph(&self, intent: Intent) -> String {
        match intent {
            _ if self.statuses.stunned => format!("The {} is stunned and will lose its turn.", self.name),
            Intent::Advance if self.statuses.pinned > 0 => format!("The {} is pinned in place and can't advance.", self.name),
            Intent::Advance => format!("The {} is closing in.", self.name),
            Intent::Light => format!("The {} readies a {}.", self.name, self.attack_name),
            Intent::Heavy => format!("The {} is winding up a {}!", self.name, self.heavy_name),
            Intent::Steal => format!("The {} is eyeing your potion pouch...", self.name),
            Intent::Pounce => format!("The {} crouches low, ready to pounce!", self.name),
            Intent::Shell => format!("The {} is pulling into its shell.", self.name),
            Intent::Song => format!("The {} draws breath to sing...", self.name),
            Intent::Burrow => format!("The {} is diving under the sand!", self.name),
            Intent::Erupt => format!("The ground shakes beneath you. The {} is about to erupt!", self.name),
            Intent::Warp => format!("The {} bends the starlight around you...", self.name),
            Intent::Charge => format!("The {} spreads its wings, and lightning crackles across its feathers...", self.name),
            Intent::Lightning => format!("The {} is about to call down the lightning! Defend to ground it!", self.name),
        }
    }

    /// How many steps it closes per turn.
    pub fn stride(&self) -> u32 {
        if self.has(Quirk::Pouncer) {
            2
        } else {
            1
        }
    }

    /// Base power of the monster's attacks, including rage and weakness.
    pub fn attack_power(&self) -> f32 {
        let rage = if self.enraged { ENRAGE_DAMAGE } else { 1.0 };
        self.attack as f32 * rage * self.statuses.damage_dealt_multiplier()
    }

    /// How effective the hero's weapon is against this monster.
    pub fn weapon_multiplier(&self, weapon: Option<&Weapon>) -> f32 {
        if !self.has(Quirk::Brittle) {
            return 1.0;
        }
        match weapon.map(|w| w.kind.as_str()) {
            None | Some("Greathammer" | "Warhammer") => 1.5,
            _ => 0.75,
        }
    }

    /// How hard the hero's strike lands on this monster: frost-scaled monsters shrug off normal
    /// strikes and crack under power attacks.
    pub fn strike_multiplier(&self, power_attack: bool) -> f32 {
        match (self.quirk, power_attack) {
            (Quirk::Frostscaled, false) => FROSTSCALE_STRIKE,
            (Quirk::Frostscaled, true) => FROSTSCALE_POWER,
            _ => 1.0,
        }
    }

    /// HP regained at the end of a turn, if the monster regenerates.
    pub fn regen_amount(&self) -> u32 {
        if self.has(Quirk::Regenerates) {
            ((self.max_hp as f32 * REGEN_FRACTION).round() as u32).max(1)
        } else {
            0
        }
    }

    /// Returns how much was actually healed.
    pub fn heal(&mut self, amount: u32) -> u32 {
        let before = self.hp;
        self.hp = (self.hp + amount).min(self.max_hp);
        self.hp - before
    }

    pub fn damage_taken_multiplier(&self) -> f32 {
        mitigation(self.armor) * self.statuses.damage_taken_multiplier()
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
    fn monsters_get_tougher_with_danger() {
        let mut rng = rand::rng();
        for name in names() {
            let (early, late) = (Monster::spawn(&[name], 0, &mut rng), Monster::spawn(&[name], 10, &mut rng));
            assert!(late.attack > early.attack && late.max_hp > early.max_hp, "{name}");
        }
    }

    #[test]
    fn mini_bosses_are_tougher_and_richer_than_their_kind() {
        let mut rng = rand::rng();
        let goblin = Monster::spawn(&["Goblin"], 0, &mut rng);
        let chief = Monster::spawn_boss("Goblin", "Goblin Chieftain", 0, (3.0, 1.25), &mut rng);
        assert_eq!((chief.name.as_str(), chief.species), ("Goblin Chieftain", "Goblin"));
        assert!(chief.boss && chief.max_hp > goblin.max_hp * 2 && chief.attack > goblin.attack);
        assert!(chief.xp > goblin.xp * 2 && chief.gold > goblin.gold * 2);
        assert_eq!(chief.quirk, goblin.quirk);
    }

    #[test]
    fn the_hearts_phases_follow_its_hp() {
        let mut rng = rand::rng();
        let mut heart = Monster::spawn_heart(0, (1.0, 1.0), &mut rng);
        assert_eq!((heart.phase, heart.quirk), (1, Quirk::Shellbound));
        heart.hp = heart.max_hp * 2 / 3;
        assert_eq!(heart.phase_for_hp(), 2);
        heart.enter_phase(2);
        assert!(heart.has(Quirk::Lure) && heart.has(Quirk::Venom) && !heart.has(Quirk::Shellbound));
        heart.hp = heart.max_hp / 4;
        assert_eq!(heart.phase_for_hp(), 3);
        heart.enter_phase(3);
        assert!(heart.has(Quirk::Burrower) && heart.has(Quirk::Berserker) && heart.regen_amount() > 0);
        assert!(heart.quirk_summary().starts_with("Phase 3 of 3"));
    }

    #[test]
    fn frost_scales_reward_power_attacks() {
        let mut rng = rand::rng();
        let wyrm = Monster::spawn(&["Ice Wyrm"], 0, &mut rng);
        assert!(wyrm.strike_multiplier(false) < 1.0 && wyrm.strike_multiplier(true) > 1.0);
        let yeti = Monster::spawn(&["Yeti"], 0, &mut rng);
        assert_eq!((yeti.strike_multiplier(false), yeti.strike_multiplier(true)), (1.0, 1.0));
    }

    #[test]
    fn thieves_only_steal_when_there_is_something_to_take() {
        let mut rng = rand::rng();
        let goblin = Monster::spawn(&["Goblin"], 0, &mut rng);
        assert_eq!(goblin.quirk, Quirk::Thief);
        assert!((0..200).all(|_| goblin.choose_intent(0, 0, &mut rng) != Intent::Steal));
        assert!((0..200).any(|_| goblin.choose_intent(3, 0, &mut rng) == Intent::Steal));
    }

    #[test]
    fn rare_elites_are_tougher_and_richer_than_ordinary_monsters() {
        let mut rng = rand::rng();
        let wolf = Monster::spawn(&["Dire Wolf"], 2, &mut rng);
        let elite = Monster::spawn_elite(&["Dire Wolf"], 2, &mut rng);
        assert!(elite.elite && !elite.boss);
        assert_eq!(elite.name, "Elite Dire Wolf");
        assert!(elite.max_hp > wolf.max_hp && elite.attack > wolf.attack && elite.armor > wolf.armor);
        assert!(elite.xp > wolf.xp * 2 && elite.gold > wolf.gold * 2);
    }
}
