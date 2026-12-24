//! The sound outputs breve can switch between: what each is called and drawn as, which one plays,
//! and which one a tap of the shortcut goes to.

use crate::headset::Form;

/// What an output is drawn as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Speaker,
    Headphones,
    StemBuds,
    Buds,
    /// A monitor's or a TV's speakers.
    Screen,
}

impl From<Form> for Kind {
    fn from(form: Form) -> Self {
        match form {
            Form::StemBuds => Kind::StemBuds,
            Form::Buds => Kind::Buds,
            Form::OverEar => Kind::Headphones,
            Form::Speaker => Kind::Speaker,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    /// What the system calls it by.
    pub id: String,
    pub name: String,
    /// The sound card or adapter it belongs to, to tell two of one name apart; may be empty.
    pub adapter: String,
    pub kind: Kind,
    pub battery: Option<u8>,
}

#[derive(Default)]
pub struct Outputs {
    list: Vec<Output>,
    /// The ids of the one playing and the one that played before it.
    playing: Option<String>,
    before: Option<String>,
}

impl Outputs {
    /// What the system lists now, and which one plays. Whether anything changed.
    pub fn set(&mut self, list: Vec<Output>, playing: Option<String>) -> bool {
        let changed = self.list != list || self.playing != playing;
        self.list = list;
        self.now_playing(playing);
        changed
    }

    fn now_playing(&mut self, id: Option<String>) {
        if self.playing != id {
            self.before = std::mem::replace(&mut self.playing, id);
        }
    }

    pub fn list(&self) -> &[Output] {
        &self.list
    }

    /// There is something to switch to.
    pub fn is_choice(&self) -> bool {
        self.list.len() > 1
    }

    fn place(&self, id: Option<&String>) -> Option<usize> {
        self.list.iter().position(|output| Some(&output.id) == id)
    }

    pub fn playing(&self) -> Option<usize> {
        self.place(self.playing.as_ref())
    }

    /// Play the output at `at`: the id to ask the system for.
    pub fn play(&mut self, at: usize) -> Option<String> {
        let id = self.list.get(at)?.id.clone();
        self.now_playing(Some(id.clone()));
        Some(id)
    }

    /// Where a tap of the shortcut goes: first to the output that played last, then, from the one
    /// `marked`, down the list and round.
    pub fn tapped(&self, marked: Option<usize>) -> usize {
        let next = |at: usize| (at + 1) % self.list.len().max(1);
        match marked {
            Some(at) => next(at),
            None => {
                (self.place(self.before.as_ref())).unwrap_or_else(|| self.playing().map_or(0, next))
            }
        }
    }

    /// The name to show for the output at `at`, with its adapter where another has the same name.
    pub fn label(&self, at: usize) -> String {
        let Some(output) = self.list.get(at) else {
            return String::new();
        };
        let alone = self.list.iter().filter(|o| o.name == output.name).count() < 2;
        if alone || output.adapter.is_empty() {
            output.name.clone()
        } else {
            format!("{} ({})", output.name, output.adapter)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(id: &str, name: &str, adapter: &str) -> Output {
        Output {
            id: id.into(),
            name: name.into(),
            adapter: adapter.into(),
            kind: Kind::Speaker,
            battery: None,
        }
    }

    fn three() -> Vec<Output> {
        vec![
            output("a", "Speakers", "Realtek"),
            output("b", "AirPods Pro", ""),
            output("c", "Speakers", "USB Audio"),
        ]
    }

    #[test]
    fn the_first_tap_goes_back_to_the_last_output_and_the_next_ones_down_the_list() {
        let mut outputs = Outputs::default();
        outputs.set(three(), Some("a".into()));
        assert_eq!(outputs.tapped(None), 1, "nothing played before: the next");
        assert_eq!(outputs.play(2), Some("c".into()));
        assert_eq!(outputs.tapped(None), 0);
        assert_eq!(outputs.tapped(Some(0)), 1);
        assert_eq!(outputs.tapped(Some(2)), 0, "round again");
        outputs.play(0);
        assert_eq!(outputs.tapped(None), 2, "and back");
    }

    #[test]
    fn a_last_output_that_is_gone_is_passed_over() {
        let mut outputs = Outputs::default();
        outputs.set(three(), Some("b".into()));
        outputs.play(0);
        let without = vec![three().remove(0), three().remove(2)];
        assert!(outputs.set(without, Some("a".into())));
        assert_eq!(outputs.tapped(None), 1);
    }

    #[test]
    fn the_system_saying_what_was_just_chosen_changes_nothing() {
        let mut outputs = Outputs::default();
        outputs.set(three(), Some("a".into()));
        outputs.play(1);
        assert!(!outputs.set(three(), Some("b".into())));
        assert_eq!(outputs.tapped(None), 0);
    }

    #[test]
    fn two_of_one_name_are_told_apart_by_their_adapter() {
        let mut outputs = Outputs::default();
        outputs.set(three(), None);
        let labels: Vec<_> = (0..3).map(|at| outputs.label(at)).collect();
        assert_eq!(
            labels,
            ["Speakers (Realtek)", "AirPods Pro", "Speakers (USB Audio)"]
        );
        assert_eq!((outputs.playing(), outputs.is_choice()), (None, true));
        assert_eq!(Outputs::default().tapped(None), 0);
    }
}
