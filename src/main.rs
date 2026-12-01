use iced::widget::{button, column, container, progress_bar, row, text, Column, Row};
use iced::{Center, Element, Fill, Theme};
use rand::Rng;

fn main() -> iced::Result {
    iced::application(Game::default, Game::update, Game::view)
        .title("Iced Iced Baby: Battle!")
        .window_size((720.0, 720.0))
        .centered()
        .run()
}

// ============================================================================
// Element types
// ============================================================================

/// The elemental type of a creature or a move (Fire beats Grass, etc.).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementType {
    Normal,
    Fire,
    Water,
    Grass,
}

impl ElementType {
    /// Damage multiplier when a move of type `self` hits a creature of type `defender`.
    pub fn effectiveness(self, defender: ElementType) -> f32 {
        use ElementType::*;
        match (self, defender) {
            (Fire, Grass) | (Water, Fire) | (Grass, Water) => 2.0,
            (Fire, Water) | (Water, Grass) | (Grass, Fire) => 0.5,
            (Fire, Fire) | (Water, Water) | (Grass, Grass) => 0.5,
            _ => 1.0,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            ElementType::Normal => "Normal",
            ElementType::Fire => "Fire",
            ElementType::Water => "Water",
            ElementType::Grass => "Grass",
        }
    }
}

// ============================================================================
// Moves
// ============================================================================

#[derive(Debug, Clone, Copy)]
pub struct Move {
    pub name: &'static str,
    pub element: ElementType,
    pub power: u32,
    /// Chance to hit, out of 100.
    pub accuracy: u32,
    pub max_pp: u32,
}

const TACKLE: Move = Move { name: "Tackle", element: ElementType::Normal, power: 40, accuracy: 100, max_pp: 35 };
const QUICK_JAB: Move = Move { name: "Quick Jab", element: ElementType::Normal, power: 60, accuracy: 95, max_pp: 20 };
const EMBER: Move = Move { name: "Ember", element: ElementType::Fire, power: 40, accuracy: 100, max_pp: 25 };
const FLAME_BURST: Move = Move { name: "Flame Burst", element: ElementType::Fire, power: 90, accuracy: 85, max_pp: 10 };
const SPLASH_SHOT: Move = Move { name: "Splash Shot", element: ElementType::Water, power: 40, accuracy: 100, max_pp: 25 };
const TIDAL_CRASH: Move = Move { name: "Tidal Crash", element: ElementType::Water, power: 90, accuracy: 85, max_pp: 10 };
const LEAF_FLICK: Move = Move { name: "Leaf Flick", element: ElementType::Grass, power: 40, accuracy: 100, max_pp: 25 };
const THORN_STORM: Move = Move { name: "Thorn Storm", element: ElementType::Grass, power: 90, accuracy: 85, max_pp: 10 };

/// Used automatically when a creature has no PP left on any move. Hurts the user too.
const STRUGGLE: Move = Move { name: "Struggle", element: ElementType::Normal, power: 50, accuracy: 100, max_pp: 1 };

const POTION_HEAL: u32 = 20;
const STARTING_POTIONS: u32 = 3;
const LOG_LINES_SHOWN: usize = 8;

// ============================================================================
// Creatures
// ============================================================================

#[derive(Debug, Clone)]
pub struct MoveSlot {
    pub mv: Move,
    pub pp: u32,
}

#[derive(Debug, Clone)]
pub struct Creature {
    pub name: String,
    pub element: ElementType,
    pub level: u32,
    pub max_hp: u32,
    pub hp: u32,
    pub attack: u32,
    pub defense: u32,
    pub speed: u32,
    pub moves: Vec<MoveSlot>,
}

impl Creature {
    pub fn new(
        name: &str,
        element: ElementType,
        (max_hp, attack, defense, speed): (u32, u32, u32, u32),
        moves: &[Move],
    ) -> Self {
        Self {
            name: name.to_string(),
            element,
            level: 10,
            max_hp,
            hp: max_hp,
            attack,
            defense,
            speed,
            moves: moves.iter().map(|&mv| MoveSlot { mv, pp: mv.max_pp }).collect(),
        }
    }

    pub fn is_fainted(&self) -> bool {
        self.hp == 0
    }

    pub fn take_damage(&mut self, amount: u32) {
        self.hp = self.hp.saturating_sub(amount);
    }

    /// Heals up to `amount`, never above max HP. Returns how much was actually restored.
    pub fn heal(&mut self, amount: u32) -> u32 {
        let before = self.hp;
        self.hp = (self.hp + amount).min(self.max_hp);
        self.hp - before
    }

    /// Indexes of moves that still have PP.
    pub fn usable_moves(&self) -> Vec<usize> {
        (0..self.moves.len()).filter(|&i| self.moves[i].pp > 0).collect()
    }
}

/// Every creature you can pick (and fight against).
fn roster() -> Vec<Creature> {
    vec![
        //                                       (hp, atk, def, spd)
        Creature::new("Emberpup", ElementType::Fire, (44, 56, 42, 60), &[TACKLE, EMBER, FLAME_BURST, QUICK_JAB]),
        Creature::new("Tidalfin", ElementType::Water, (50, 48, 56, 44), &[TACKLE, SPLASH_SHOT, TIDAL_CRASH, QUICK_JAB]),
        Creature::new("Sproutle", ElementType::Grass, (48, 50, 50, 50), &[TACKLE, LEAF_FLICK, THORN_STORM, QUICK_JAB]),
    ]
}

// ============================================================================
// Battle logic
// ============================================================================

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
            Action::Potion => self.potions > 0 && self.player.hp < self.player.max_hp,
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

// ============================================================================
// UI (iced)
// ============================================================================

#[derive(Debug, Clone)]
pub enum Message {
    ChooseCreature(usize),
    UseMove(usize),
    Struggle,
    UsePotion,
    PlayAgain,
}

pub enum Game {
    Choosing,
    InBattle(Battle),
}

impl Default for Game {
    fn default() -> Self {
        Game::Choosing
    }
}

impl Game {
    pub fn update(&mut self, message: Message) {
        match message {
            Message::ChooseCreature(i) => *self = Game::InBattle(Battle::new(i)),
            Message::PlayAgain => *self = Game::Choosing,
            Message::UseMove(i) => self.battle_action(Action::UseMove(i)),
            Message::Struggle => self.battle_action(Action::Struggle),
            Message::UsePotion => self.battle_action(Action::Potion),
        }
    }

    fn battle_action(&mut self, action: Action) {
        if let Game::InBattle(battle) = self {
            battle.take_turn(action);
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let content = match self {
            Game::Choosing => choose_view(),
            Game::InBattle(battle) => battle_view(battle),
        };

        container(content).padding(30).width(Fill).height(Fill).into()
    }
}

fn choose_view() -> Element<'static, Message> {
    let cards = roster().into_iter().enumerate().map(|(i, c)| {
        let card = column![
            text(c.name).size(24),
            text(c.element.name()).size(16),
            text(format!("HP {}  ATK {}", c.max_hp, c.attack)).size(14),
            text(format!("DEF {}  SPD {}", c.defense, c.speed)).size(14),
        ]
        .spacing(6)
        .align_x(Center);

        button(card).padding(16).width(Fill).on_press(Message::ChooseCreature(i)).into()
    });

    column![
        text("Choose your partner!").size(32),
        text("Fire beats Grass, Grass beats Water, Water beats Fire.").size(14),
        Row::with_children(cards).spacing(16),
    ]
    .spacing(24)
    .align_x(Center)
    .width(Fill)
    .into()
}

fn battle_view(battle: &Battle) -> Element<'_, Message> {
    let log_lines = battle.log.iter().rev().take(LOG_LINES_SHOWN).rev().map(|line| text(line).size(14).into());
    let log = container(Column::with_children(log_lines).spacing(2)).padding(12).width(Fill).height(190).style(container::bordered_box);

    let controls: Element<'_, Message> = match battle.outcome {
        Some(outcome) => {
            let headline = match outcome {
                Outcome::Won => "Victory!",
                Outcome::Lost => "Defeat...",
            };
            column![text(headline).size(28), button("Play again").padding(10).on_press(Message::PlayAgain)]
                .spacing(12)
                .align_x(Center)
                .width(Fill)
                .into()
        }
        None => action_buttons(battle),
    };

    column![
        row![iced::widget::space::horizontal(), creature_panel(&battle.enemy)],
        row![creature_panel(&battle.player), iced::widget::space::horizontal()],
        log,
        controls,
    ]
    .spacing(16)
    .into()
}

fn creature_panel(creature: &Creature) -> Element<'_, Message> {
    let ratio = creature.hp as f32 / creature.max_hp as f32;
    let bar_style: fn(&Theme) -> progress_bar::Style = if ratio > 0.5 {
        progress_bar::success
    } else if ratio > 0.2 {
        progress_bar::warning
    } else {
        progress_bar::danger
    };

    let panel = column![
        row![text(&creature.name).size(20), iced::widget::space::horizontal(), text(format!("Lv. {}", creature.level)).size(14)]
            .align_y(Center),
        text(creature.element.name()).size(12),
        progress_bar(0.0..=creature.max_hp as f32, creature.hp as f32).girth(10).style(bar_style),
        text(format!("HP {}/{}", creature.hp, creature.max_hp)).size(14),
    ]
    .spacing(6);

    container(panel).padding(12).width(300).style(container::rounded_box).into()
}

fn action_buttons(battle: &Battle) -> Element<'_, Message> {
    let player = &battle.player;

    let move_button = |i: usize| -> Element<'_, Message> {
        let slot = &player.moves[i];
        let label = column![
            text(slot.mv.name).size(18),
            text(format!("{} · {}/{} PP", slot.mv.element.name(), slot.pp, slot.mv.max_pp)).size(12),
        ]
        .spacing(2);
        button(label).padding(10).width(Fill).on_press_maybe((slot.pp > 0).then_some(Message::UseMove(i))).into()
    };

    // Lay the moves out in a 2-column grid.
    let indexes: Vec<usize> = (0..player.moves.len()).collect();
    let rows = indexes.chunks(2).map(|pair| Row::with_children(pair.iter().map(|&i| move_button(i))).spacing(10).into());
    let mut grid = Column::with_children(rows).spacing(10);

    if player.usable_moves().is_empty() {
        grid = grid.push(button("Struggle").padding(10).width(Fill).on_press(Message::Struggle));
    }

    let can_heal = battle.potions > 0 && player.hp < player.max_hp;
    let potion = button(text(format!("Potion x{}", battle.potions)))
        .padding(10)
        .on_press_maybe(can_heal.then_some(Message::UsePotion));

    row![grid, potion].spacing(10).into()
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_chart() {
        assert_eq!(ElementType::Fire.effectiveness(ElementType::Grass), 2.0);
        assert_eq!(ElementType::Water.effectiveness(ElementType::Fire), 2.0);
        assert_eq!(ElementType::Grass.effectiveness(ElementType::Water), 2.0);
        assert_eq!(ElementType::Fire.effectiveness(ElementType::Water), 0.5);
        assert_eq!(ElementType::Normal.effectiveness(ElementType::Fire), 1.0);
    }

    #[test]
    fn heal_is_capped_at_max_hp() {
        let mut c = roster().remove(0);
        c.take_damage(5);
        assert_eq!(c.heal(POTION_HEAL), 5);
        assert_eq!(c.hp, c.max_hp);
    }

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
