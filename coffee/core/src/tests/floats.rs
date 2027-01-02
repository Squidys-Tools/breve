use model::player::Size;

use super::*;
use crate::floating::{self, Act as Float};
use crate::stash::{Act as On, Choice, Event as Said, Of};

impl Desk {
    fn stash(&mut self, act: On) {
        self.act(Act::Stash(act));
    }

    fn tell(&mut self, said: Said) {
        self.hear(Event::Stash(said));
    }

    fn holding(files: &[&str]) -> Self {
        let mut desk = Self::new();
        desk.tell(Said::Dropped(files.iter().map(PathBuf::from).collect()));
        let answers = files.iter().map(|file| (file.into(), false, Some(9)));
        desk.hear(Event::Stat(answers.collect()));
        desk.ms(1500);
        desk
    }

    fn stashed(&self) -> Vec<String> {
        let items = self.app.stash.files.items();
        items.iter().map(|item| item.name()).collect()
    }
}

#[test]
fn files_go_from_the_ledge_to_the_stash() {
    let mut desk = Desk::new();
    desk.hear(Event::Dropped(vec!["/a.txt".into(), "/b.txt".into()]));
    desk.act(Act::Ledge(ledge::Act::Stash));
    desk.ms(1500);
    assert!(desk.app.ledge.ledge.is_empty());
    assert_eq!(desk.stashed(), ["a.txt", "b.txt"]);
    assert!(desk.app.stash.float.is_open());
    assert!(
        desk.asks
            .contains(&Ask::SaveStash("/a.txt\n/b.txt\n".into()))
    );
}

#[test]
fn an_empty_stash_waits_for_a_late_drop_and_then_goes() {
    let mut desk = Desk::new();
    desk.tell(Said::Shaken);
    desk.ms(3000);
    assert!(desk.app.stash.float.is_open());
    desk.tell(Said::LetGo);
    desk.ms(1000);
    assert!(desk.app.stash.float.is_open());
    desk.ms(3000);
    assert!(!desk.app.stash.float.is_seen());

    desk.tell(Said::Shaken);
    desk.tell(Said::LetGo);
    desk.tell(Said::Dropped(vec!["/a.txt".into()]));
    desk.ms(3000);
    assert!(desk.app.stash.float.is_open());
}

#[test]
fn what_is_dragged_out_is_gone_and_the_last_takes_it_along() {
    let mut desk = Desk::holding(&["/a.txt", "/b.txt"]);
    desk.stash(On::DragOut(Of::File(0)));
    desk.ms(10);
    assert!(desk.asks.contains(&Ask::DragOut(vec!["/a.txt".into()])));
    desk.act(Act::Ledge(ledge::Act::TookOut(vec!["/a.txt".into()])));
    assert_eq!(desk.stashed(), ["b.txt"]);
    desk.act(Act::Ledge(ledge::Act::TookOut(vec!["/b.txt".into()])));
    desk.ms(2000);
    assert!(!desk.app.stash.float.is_seen());
}

#[test]
fn a_file_is_renamed_once_its_name_can_be() {
    let mut desk = Desk::holding(&["/a.txt"]);
    desk.stash(On::Menu(Some((Of::File(0), 0.0, 0.0))));
    desk.stash(On::Choose(Choice::Rename));
    desk.ms(10);
    assert!(desk.asks.contains(&Ask::Keys(Keys::Stash)));
    assert_eq!(desk.app.stash.rename.as_ref().unwrap().stem, 1);
    desk.stash(On::Type("a/b.txt".into()));
    desk.stash(On::Commit);
    assert!(desk.app.stash.rename.as_ref().unwrap().problem.is_some());
    desk.stash(On::Type("b.txt".into()));
    desk.stash(On::Commit);
    desk.ms(10);
    let ask = Ask::Rename("/a.txt".into(), "b.txt".into());
    assert!(desk.asks.contains(&ask));
    desk.tell(Said::Renamed("/a.txt".into(), Ok("/b.txt".into())));
    desk.ms(10);
    assert_eq!(desk.stashed(), ["b.txt"]);
    assert_eq!(desk.asks.last(), Some(&Ask::Keys(Keys::None)));
}

#[test]
fn its_menu_suits_what_it_is_on() {
    let desk = Desk::holding(&["/a.txt", "/b.txt"]);
    let has = |of, choice| (desk.app.stash.choices(of).iter()).any(|(each, _)| *each == choice);
    assert!(has(Of::File(0), Choice::Rename));
    assert!(!has(Of::Stack, Choice::Rename));
    assert!(has(Of::Stack, Choice::Transform));
    assert!(desk.app.stash.choices(Of::File(7)).is_empty());
}

#[test]
fn the_player_grows_about_its_middle_and_costs_nothing_paused() {
    let mut desk = Desk::new();
    desk.act(Act::Floating(Float::Toggle));
    desk.ms(1500);
    let at = desk.app.floating.float.at;
    desk.act(Act::Floating(Float::Resize(Size::Expanded)));
    desk.ms(1500);
    assert_eq!(desk.app.floating.float.at, at);
    let look = desk.app.floating.float.look(floating::STAGE).unwrap();
    assert!((look.body.height - floating::dims(Size::Expanded).1).abs() < 0.6);
    desk.ticks = 0;
    desk.pass(Duration::from_secs(600));
    assert_eq!(desk.ticks, 1);
}

#[test]
fn pulled_out_it_has_its_art_under_the_pointer() {
    let mut desk = Desk::new();
    desk.act(Act::Floating(Float::PullOut(-120.0, 40.0)));
    desk.ms(10);
    let look = desk.app.floating.float.look(floating::STAGE).unwrap();
    let at = desk.app.floating.float.at;
    let left = at.0 - look.body.width / 2.0;
    let top = at.1 - look.body.height / 2.0;
    assert!((left + floating::PAD + floating::ART / 2.0 + 120.0).abs() < 1.0);
    assert!((top + 14.0 + floating::ART / 2.0 - 40.0).abs() < 1.0);
}
