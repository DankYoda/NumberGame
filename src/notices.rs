//! Brief messages over the map about what just happened (a won fight, a level up, arriving somewhere).
//! Each one shows for a few seconds, longer for longer messages, then fades away.

use iced::time::{Duration, Instant};

/// The most notices on screen at once; older ones make way for newer.
const MOST_SHOWN: usize = 4;
/// How long a notice shows before it starts fading: a base time, plus a little more for each letter.
const BASE_TIME: Duration = Duration::from_secs(3);
const TIME_PER_LETTER: Duration = Duration::from_millis(50);
const LONGEST_TIME: Duration = Duration::from_secs(12);
/// How long a notice takes to fade away.
const FADE: Duration = Duration::from_millis(800);

#[derive(Default)]
pub struct Notices {
    list: Vec<(String, Instant)>,
}

impl Notices {
    pub fn push(&mut self, text: impl Into<String>, now: Instant) {
        self.list.retain(|(text, at)| now.saturating_duration_since(*at) < lifetime(text));
        self.list.push((text.into(), now));
    }

    /// The notices to show, oldest first, each with how opaque it is (1 until it starts fading, then down to 0).
    pub fn shown(&self, now: Instant) -> Vec<(&str, f32)> {
        let live: Vec<(&str, f32)> = self
            .list
            .iter()
            .filter_map(|(text, at)| {
                let left = lifetime(text).saturating_sub(now.saturating_duration_since(*at));
                (!left.is_zero()).then(|| (text.as_str(), (left.as_secs_f32() / FADE.as_secs_f32()).min(1.0)))
            })
            .collect();
        live[live.len().saturating_sub(MOST_SHOWN)..].to_vec()
    }

    /// Whether any notice is still on screen, so the screen needs redrawing as they fade.
    pub fn active(&self, now: Instant) -> bool {
        !self.shown(now).is_empty()
    }
}

/// How long `text` stays on screen, fade included.
fn lifetime(text: &str) -> Duration {
    (BASE_TIME + TIME_PER_LETTER * text.chars().count() as u32).min(LONGEST_TIME) + FADE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_show_then_fade_then_go() {
        let start = Instant::now();
        let mut notices = Notices::default();
        notices.push("Level up!", start);
        assert_eq!(notices.shown(start), vec![("Level up!", 1.0)]);
        let life = lifetime("Level up!");
        let fading = notices.shown(start + life - FADE / 2);
        assert!(fading[0].1 > 0.0 && fading[0].1 < 1.0, "{fading:?}");
        assert!(!notices.active(start + life));
    }

    #[test]
    fn longer_notices_stay_longer() {
        assert!(lifetime(&"word ".repeat(20)) > lifetime("Hi."));
        assert!(lifetime(&"word ".repeat(1000)) <= LONGEST_TIME + FADE);
    }

    #[test]
    fn only_the_newest_few_show() {
        let now = Instant::now();
        let mut notices = Notices::default();
        for i in 0..MOST_SHOWN + 2 {
            notices.push(format!("{i}"), now);
        }
        let shown: Vec<&str> = notices.shown(now).into_iter().map(|(text, _)| text).collect();
        assert_eq!(shown.len(), MOST_SHOWN);
        assert_eq!(shown.last(), Some(&(MOST_SHOWN + 1).to_string().as_str()));
    }
}
