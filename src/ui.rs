use iced::widget::{button, column, container, progress_bar, row, space, text, Column, Row};
use iced::{Center, Element, Fill, Theme};

use crate::battle::{Action, Battle, Outcome};
use crate::creature::{roster, Creature};

const LOG_LINES_SHOWN: usize = 8;

#[derive(Debug, Clone)]
pub enum Message {
    ChooseCreature(usize),
    UseMove(usize),
    Struggle,
    UsePotion,
    PlayAgain,
}

#[derive(Default)]
pub enum Game {
    #[default]
    Choosing,
    InBattle(Battle),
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
    let log = container(Column::with_children(log_lines).spacing(2))
        .padding(12)
        .width(Fill)
        .height(190)
        .style(container::bordered_box);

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
        row![space::horizontal(), creature_panel(&battle.enemy)],
        row![creature_panel(&battle.player), space::horizontal()],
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
        row![text(&creature.name).size(20), space::horizontal(), text(format!("Lv. {}", creature.level)).size(14)]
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
    let rows = indexes
        .chunks(2)
        .map(|pair| Row::with_children(pair.iter().map(|&i| move_button(i))).spacing(10).into());
    let mut grid = Column::with_children(rows).spacing(10);

    if player.usable_moves().is_empty() {
        grid = grid.push(button("Struggle").padding(10).width(Fill).on_press(Message::Struggle));
    }

    let potion = button(text(format!("Potion x{}", battle.potions)))
        .padding(10)
        .on_press_maybe(battle.can_use_potion().then_some(Message::UsePotion));

    row![grid, potion].spacing(10).into()
}
