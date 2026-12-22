//! The one transfer there can be, from being asked about to its last file, shared by the
//! threads its requests come in on and the panel that shows it.

use std::io;
use std::net::{Ipv4Addr, Shutdown, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use async_channel::Sender;

use super::landing::Landing;
use crate::log;
use crate::log::LogErr;
use model::download::Ticker;
use model::localsend::Device;
use model::localsend::receive::{Coming, Session};

/// How often a waiting question looks whether its sender is still there.
const LOOK: Duration = Duration::from_millis(500);
/// How often a transfer looks whether its sender has gone silent.
const CHECK: Duration = Duration::from_secs(5);

/// What the panel hears.
pub enum Event {
    Asked {
        from: Device,
        /// The file's name, or how many there are.
        what: String,
        size: u64,
        desk: Arc<Desk>,
    },
    /// The sender took its question back, or receiving was switched off.
    Withdrawn,
    Progress(f32),
    Over(Over),
}

pub struct Over {
    pub landed: Vec<PathBuf>,
    /// How many files came, out of how many.
    pub came: usize,
    pub of: usize,
    pub stopped: bool,
    /// What went wrong, if it was here.
    pub why: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    /// The sender is gone.
    Withdrawn,
}

enum State {
    Free,
    Asking {
        from: Ipv4Addr,
        answer: Option<Answer>,
    },
    Taking(Box<Taking>),
}

struct Taking {
    session: Session,
    landing: Arc<Mutex<Landing>>,
    /// The connections files come in on, to shut when it is stopped.
    sockets: Vec<(usize, TcpStream)>,
    /// Stopped here, or by the sender.
    stopped: Option<Stopped>,
    through: u64,
    total: u64,
    ticker: Ticker,
    why: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stopped {
    Here,
    There,
}

pub struct Desk {
    state: Mutex<State>,
    changed: Condvar,
    events: Sender<Event>,
}

impl Desk {
    pub fn new(events: Sender<Event>) -> Desk {
        Desk {
            state: Mutex::new(State::Free),
            changed: Condvar::new(),
            events,
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|err| err.into_inner())
    }

    fn wait<'a>(&self, state: MutexGuard<'a, State>, most: Duration) -> MutexGuard<'a, State> {
        (self.changed.wait_timeout(state, most))
            .unwrap_or_else(|err| err.into_inner())
            .0
    }

    pub fn tell(&self, event: Event) {
        self.events.try_send(event).log_err();
    }

    /// Take the desk for a question from `from`; false if someone has it.
    pub fn claim(&self, from: Ipv4Addr) -> bool {
        let mut state = self.state();
        if !matches!(*state, State::Free) {
            return false;
        }
        *state = State::Asking { from, answer: None };
        true
    }

    /// The person's answer, or that the sender is `gone`.
    pub fn await_answer(&self, mut gone: impl FnMut() -> bool) -> Answer {
        let mut state = self.state();
        loop {
            match &*state {
                State::Asking { answer: None, .. } => {}
                State::Asking {
                    answer: Some(answer),
                    ..
                } => return *answer,
                State::Free | State::Taking(_) => return Answer::Withdrawn,
            }
            state = self.wait(state, LOOK);
            if gone() {
                return Answer::Withdrawn;
            }
        }
    }

    /// Answer the question, if it is still there.
    pub fn answer(&self, given: Answer) {
        if let State::Asking { answer, .. } = &mut *self.state()
            && answer.is_none()
        {
            *answer = Some(given);
        }
        self.changed.notify_all();
    }

    pub fn free(&self) {
        *self.state() = State::Free;
        self.changed.notify_all();
    }

    /// The question was answered yes: take the files of `session`.
    pub fn take(&self, session: Session, landing: Landing, total: u64) {
        *self.state() = State::Taking(Box::new(Taking {
            session,
            landing: Arc::new(Mutex::new(landing)),
            sockets: Vec::new(),
            stopped: None,
            through: 0,
            total,
            ticker: Ticker::default(),
            why: None,
        }));
    }

    /// Give up the transfer from here.
    pub fn stop(&self) {
        if let State::Taking(taking) = &mut *self.state() {
            taking.stop(Stopped::Here);
        }
        self.changed.notify_all();
    }

    /// Someone at `from` says it is over: the sender does, or it is nobody's business.
    pub fn cancelled(&self, from: Ipv4Addr, session: Option<&str>) -> bool {
        let known = match &mut *self.state() {
            State::Free => false,
            State::Asking {
                from: asking,
                answer,
            } => {
                let known = *asking == from;
                if known {
                    *answer = Some(Answer::Withdrawn);
                }
                known
            }
            State::Taking(taking) => {
                let known = taking.session.is(from, session);
                if known {
                    taking.stop(Stopped::There);
                }
                known
            }
        };
        self.changed.notify_all();
        known
    }

    /// Let a file in that comes on `socket`, if it is expected.
    pub fn begin(
        &self,
        from: Ipv4Addr,
        session: Option<&str>,
        (file, token): (&str, &str),
        socket: &TcpStream,
    ) -> Option<(Coming, Arc<Mutex<Landing>>)> {
        let mut state = self.state();
        let State::Taking(taking) = &mut *state else {
            return None;
        };
        if taking.stopped.is_some() || !taking.session.is(from, session) {
            return None;
        }
        let socket = socket.try_clone().log_err()?;
        let coming = taking.session.begin(file, token, Instant::now())?;
        taking.sockets.push((coming.at, socket));
        Some((coming, taking.landing.clone()))
    }

    /// `more` bytes are through; false if it was stopped meanwhile.
    pub fn through(&self, more: usize) -> bool {
        let State::Taking(taking) = &mut *self.state() else {
            return false;
        };
        taking.through += more as u64;
        if let Some(progress) = taking.ticker.tick(taking.through, taking.total) {
            self.tell(Event::Progress(progress));
        }
        taking.stopped.is_none()
    }

    /// The file `at` is in, or why it isn't: `None` if that is the sender's doing.
    pub fn end(&self, at: usize, came: Result<(), Option<String>>) {
        if let State::Taking(taking) = &mut *self.state() {
            taking.sockets.retain(|(file, _)| *file != at);
            taking.session.end(at, came.is_ok(), Instant::now());
            if let Err(Some(why)) = came {
                taking.why.get_or_insert(why);
            }
        }
        self.changed.notify_all();
    }

    /// Stay until the transfer is over, then tell of it and free the desk.
    pub fn see_through(&self) {
        let mut state = self.state();
        loop {
            let State::Taking(taking) = &*state else {
                return;
            };
            let stopped = taking.stopped.is_some() && !taking.session.busy();
            if stopped || taking.session.over(Instant::now()) {
                break;
            }
            state = self.wait(state, CHECK);
        }
        let State::Taking(taking) = std::mem::replace(&mut *state, State::Free) else {
            return;
        };
        drop(state);
        let (came, of) = taking.session.tally();
        log(&format!("localsend received {came} of {of}"));
        let landing = Arc::into_inner(taking.landing).map(Mutex::into_inner);
        self.tell(Event::Over(Over {
            landed: (landing.and_then(Result::ok)).map_or_else(Vec::new, Landing::landed),
            came,
            of,
            stopped: taking.stopped == Some(Stopped::Here),
            why: taking.why,
        }));
        self.changed.notify_all();
    }

    /// Refuse or stop what there is, and wait for it to be cleaned up, for `most` at most.
    pub fn settle(&self, most: Duration) {
        self.answer(Answer::Withdrawn);
        self.stop();
        let settled = (self.changed)
            .wait_timeout_while(self.state(), most, |state| !matches!(state, State::Free));
        if settled.is_ok_and(|(_, waited)| waited.timed_out()) {
            log("localsend stopped with a file still coming in");
        }
    }
}

impl Taking {
    fn stop(&mut self, by: Stopped) {
        self.stopped.get_or_insert(by);
        for (_, socket) in &self.sockets {
            // It may be gone already.
            socket.shutdown(Shutdown::Both).ok();
        }
    }
}

/// A landing whose lock another thread dropped in a panic is of no more use.
pub fn open(landing: &Mutex<Landing>) -> io::Result<MutexGuard<'_, Landing>> {
    (landing.lock()).map_err(|_| io::Error::other("the transfer broke off"))
}
