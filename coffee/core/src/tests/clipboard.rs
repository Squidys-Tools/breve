use jiff::Zoned;
use model::clip_actions::Action;
use model::clip_batch::Batch;
use model::clip_list::Section;
use model::clipboard::Content;

use super::*;
use crate::clipboard::{Act as On, Event as Heard, Item, Store};
use crate::panel::Step;

impl Desk {
    /// Three copies, the last of them the newest, and the palette open over them.
    fn clipboard() -> Desk {
        let mut desk = Desk::new();
        let time: Zoned = "2026-12-31T19:45:00-05:00[America/New_York]"
            .parse()
            .expect("a time");
        desk.hear(Event::Time(time));
        for copy in ["first", "https://example.com/second", "third"] {
            desk.copy(copy);
            desk.ms(5000);
        }
        desk.clip(On::Toggle);
        desk.ms(1000);
        desk
    }

    fn copy(&mut self, text: &str) {
        self.hear(Event::Clipboard(Heard::Copied(
            Content::Text(text.into()),
            None,
            None,
        )));
    }

    fn clip(&mut self, act: On) {
        self.act(Act::Clipboard(act));
    }

    fn copied(&self) -> &str {
        match self.app.clipboard.chosen().map(|entry| &entry.content) {
            Some(Content::Text(text)) => text,
            _ => "",
        }
    }

    fn pasted(&mut self) -> Option<&Vec<Batch>> {
        self.ms(10);
        self.asks.iter().rev().find_map(|ask| match ask {
            Ask::Paste(all) => Some(all),
            _ => None,
        })
    }
}

#[test]
fn the_newest_copy_comes_first_and_enter_pastes_it() {
    let mut desk = Desk::clipboard();
    assert_eq!(desk.copied(), "third");
    desk.clip(On::Step(Step::Down));
    assert_eq!(desk.copied(), "https://example.com/second");
    desk.clip(On::Enter);
    let link = Batch::Text("https://example.com/second".into());
    assert_eq!(desk.pasted(), Some(&vec![link]));
    assert!(!desk.app.clipboard.sheet.is_open());
}

#[test]
fn what_is_marked_is_pasted_together_in_that_order() {
    let mut desk = Desk::clipboard();
    desk.clip(On::Step(Step::Last));
    desk.clip(On::Do(Action::Mark));
    desk.clip(On::Step(Step::First));
    desk.clip(On::Do(Action::Mark));
    desk.clip(On::Enter);
    assert_eq!(
        desk.pasted(),
        Some(&vec![Batch::Text("first\nthird".into())])
    );
}

#[test]
fn a_pinned_copy_has_its_own_section_and_stays() {
    let mut desk = Desk::clipboard();
    desk.clip(On::Step(Step::Last));
    desk.clip(On::Do(Action::Pin));
    assert_eq!(desk.copied(), "first", "it is still on the copy it pinned");
    assert_eq!(
        desk.app.clipboard.items()[0].0,
        Item::Header(Section::Pinned)
    );
    desk.pass(Duration::from_secs(8 * 86_400));
    assert_eq!(
        desk.app.clipboard.counts().0,
        1,
        "the others were kept a week"
    );
    assert!(
        desk.asks
            .iter()
            .any(|ask| matches!(ask, Ask::Store(Store::Forget(ids)) if ids.len() == 1))
    );
}

#[test]
fn escape_steps_back_out_one_thing_at_a_time() {
    let mut desk = Desk::clipboard();
    desk.clip(On::Type("th".into()));
    desk.clip(On::Do(Action::Mark));
    desk.clip(On::Panel);
    desk.clip(On::Back);
    assert!(desk.app.clipboard.panel.is_none());
    desk.clip(On::Back);
    assert_eq!(
        (desk.app.clipboard.counts().1, &*desk.app.clipboard.query),
        (0, "th")
    );
    desk.clip(On::Back);
    assert_eq!(&*desk.app.clipboard.query, "");
    desk.clip(On::Back);
    assert!(!desk.app.clipboard.sheet.is_open());
}

#[test]
fn a_copy_made_while_it_is_open_arrives_without_moving_the_choice() {
    let mut desk = Desk::clipboard();
    desk.clip(On::Step(Step::Down));
    let on = desk.copied().to_owned();
    desk.copy("fourth");
    assert_eq!(desk.copied(), on);
    assert_eq!(desk.app.clipboard.counts().0, 4);
}

#[test]
fn with_it_closed_a_history_waits_for_its_next_expiry_and_nothing_else() {
    let mut desk = Desk::clipboard();
    desk.clip(On::Close);
    desk.ms(1000);
    desk.ticks = 0;
    desk.pass(Duration::from_secs(6 * 86_400));
    assert_eq!(desk.ticks, 1);
}
