use jiff::Zoned;
use model::launcher::actions::Action;
use model::launcher::{Entry, Kind, Launch};

use super::*;
use crate::launcher::{Act as On, Event as Heard, Keep, LIST, SIZE};
use crate::panel::Step;

fn entry(id: &str, name: &str, kind: Kind) -> Entry {
    Entry {
        id: id.into(),
        name: name.into(),
        kind,
        path: (kind == Kind::App).then(|| format!("/apps/{id}").into()),
        quick: Vec::new(),
    }
}

impl Desk {
    /// The launcher, open over a few apps, at one fixed moment.
    fn launcher() -> Desk {
        let mut desk = Desk::new();
        desk.on(On::Toggle);
        let time: Zoned = "2026-12-31T19:45:00-05:00[America/New_York]"
            .parse()
            .expect("a time");
        desk.hear(Event::Time(time));
        desk.hear(Event::Launcher(Heard::Entries(vec![
            entry("files", "Files", Kind::App),
            entry("firefox", "Firefox", Kind::App),
            entry("figma", "Figma", Kind::App),
            entry("breve:open settings", "Breve Settings", Kind::Command),
        ])));
        desk.ms(1000);
        desk
    }

    fn on(&mut self, act: On) {
        self.act(Act::Launcher(act));
    }

    fn type_in(&mut self, text: &str) {
        self.on(On::Type(text.into()));
    }

    fn chosen(&self) -> &str {
        let launcher = &self.app.launcher;
        launcher
            .entry(launcher.selected)
            .map_or("", |entry| &entry.name)
    }
}

#[test]
fn it_drops_takes_the_keys_and_gives_them_back() {
    let mut desk = Desk::launcher();
    assert_eq!(desk.app.launcher.sheet.spread().height, SIZE.1);
    assert!(desk.asks.contains(&Ask::Keys(Keys::Palette)));
    desk.on(On::Back);
    desk.ms(1000);
    assert!(!desk.app.launcher.sheet.is_seen());
    assert!(desk.asks.contains(&Ask::Keys(Keys::None)));
    desk.ticks = 0;
    desk.pass(Duration::from_secs(600));
    assert_eq!(desk.ticks, 1);
}

#[test]
fn what_is_opened_comes_first_the_next_time() {
    let mut desk = Desk::launcher();
    desk.type_in("fi");
    let first = desk.chosen().to_owned();
    desk.on(On::Step(Step::Down));
    let second = desk.chosen().to_owned();
    assert_ne!(first, second);
    desk.on(On::Enter);
    desk.ms(1000);
    let id = second.to_lowercase();
    assert!(desk.asks.contains(&Ask::Launch(id, Launch::Normal)));
    desk.on(On::Toggle);
    desk.type_in("fi");
    assert_eq!(desk.chosen(), second);
}

#[test]
fn a_sum_is_answered_and_enter_copies_it() {
    let mut desk = Desk::launcher();
    desk.type_in("10ft in m");
    let answer = desk.app.launcher.answer.clone().expect("an answer");
    assert_eq!(answer.value, "3.048 m");
    desk.on(On::Do(Action::SwapUnits));
    assert_eq!(desk.app.launcher.query, "3.048 m in ft");
    desk.type_in("10ft in m");
    desk.on(On::Enter);
    desk.ms(10);
    assert!(desk.asks.contains(&Ask::CopyText("3.048 m".into())));
    assert!(!desk.app.launcher.sheet.is_open());
}

#[test]
fn a_date_is_worked_out_from_the_time_it_was_told() {
    let mut desk = Desk::launcher();
    desk.type_in("days until 31 mar");
    let answer = desk.app.launcher.answer.clone().expect("an answer");
    assert!(answer.value.starts_with("90"), "{}", answer.value);
}

#[test]
fn files_found_for_an_older_search_are_not_listed() {
    let mut desk = Desk::launcher();
    let found = |name: &str| vec![crate::launcher::file(Path::new(name))];
    desk.type_in("bud");
    desk.type_in("budg");
    desk.hear(Event::Launcher(Heard::Files(
        "bud".into(),
        found("/home/me/bud.txt"),
    )));
    assert_eq!(desk.chosen(), "");
    desk.hear(Event::Launcher(Heard::Files(
        "budg".into(),
        found("/home/me/budget.pdf"),
    )));
    assert_eq!(desk.chosen(), "budget.pdf");
}

#[test]
fn an_alias_is_given_in_the_panel_and_found_by() {
    let mut desk = Desk::launcher();
    desk.type_in("firefox");
    desk.on(On::Panel);
    desk.type_in("alias");
    desk.on(On::Enter);
    desk.type_in("web");
    desk.on(On::Enter);
    desk.type_in("web");
    assert_eq!(desk.chosen(), "Firefox");
    desk.ms(10);
    assert!(
        desk.asks
            .iter()
            .any(|ask| matches!(ask, Ask::Keep(Keep::Bindings, _)))
    );
}

#[test]
fn escape_leaves_the_panel_before_the_launcher() {
    let mut desk = Desk::launcher();
    desk.on(On::Panel);
    assert!(desk.app.launcher.panel.is_some());
    desk.on(On::Back);
    assert!(desk.app.launcher.panel.is_none() && desk.app.launcher.sheet.is_open());
}

#[test]
fn a_command_of_breve_s_own_is_done_here() {
    let mut desk = Desk::launcher();
    desk.type_in("settings");
    desk.on(On::Enter);
    desk.ms(1000);
    assert_eq!(
        (desk.app.notch.mode(), desk.app.notch.page()),
        (Mode::Open, Page::Settings)
    );
}

#[test]
fn the_list_scrolls_no_further_than_the_chosen_row_needs() {
    let mut desk = Desk::launcher();
    let many = (0..40).map(|n| entry(&format!("app{n:02}"), &format!("App {n:02}"), Kind::App));
    desk.hear(Event::Launcher(Heard::Entries(many.collect())));
    assert_eq!(desk.app.launcher.in_view(0.0), 0.0);
    desk.on(On::Step(Step::Last));
    let launcher = &desk.app.launcher;
    assert_eq!(launcher.in_view(0.0), launcher.tall() - LIST);
    assert_eq!(
        launcher.in_view(5000.0),
        launcher.place(39).expect("the last").0
    );
}

#[test]
fn apps_that_arrive_while_it_is_open_don_t_move_the_choice() {
    let mut desk = Desk::launcher();
    desk.on(On::Step(Step::Down));
    let chosen = desk.chosen().to_owned();
    let mut more = vec![entry("aaa", "Aaa", Kind::App)];
    more.extend(
        ["figma", "firefox", "files"]
            .map(|id| entry(id, &(id[..1].to_uppercase() + &id[1..]), Kind::App)),
    );
    desk.hear(Event::Launcher(Heard::Entries(more)));
    assert_eq!(desk.chosen(), chosen);
}
