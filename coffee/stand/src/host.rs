//! The stand-in system: it answers breve's asks with made-up music, files, weather and readings.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::apps;
use crate::work::{self, Work};
use breve_core::player::{Press, status};
use breve_core::{Ask, Event, Picture, clipboard, kits, launcher, stash, transform};
use breve_ui::{Breve, Host};
use coffee::Pixels;
use model::calendar::{Date, Weekday};
use model::glance::{Glance, Key};
use model::headset::Form;
use model::hud::{Lock, LockKey, Power};
use model::media::{Controls, Event as Media, Repeat, Timeline, Track};
use model::stats::{Capacity, CpuTimes, Reading, Traffic};
use model::weather::{Condition, Forecast, Hour};

const SONG: Duration = Duration::from_secs(214);

pub struct Stand {
    controls: Controls,
    playing: bool,
    /// Counts the readings, which the made-up figures wander by.
    beat: u32,
    /// How many of the processor's ticks so far were spent working, of a hundred to a reading.
    busy: u64,
    work: Work,
}

impl Default for Stand {
    fn default() -> Self {
        Self::new()
    }
}

impl Stand {
    pub fn new() -> Self {
        Self {
            controls: Controls {
                previous: true,
                play_pause: true,
                next: true,
                seek: true,
                shuffle: Some(false),
                repeat: Some(Repeat::Off),
            },
            playing: true,
            beat: 0,
            busy: 0,
            work: Work::default(),
        }
    }

    fn playback(&self) -> Event {
        Event::Media(Media::Playback {
            status: status(self.playing),
            controls: self.controls,
            at: Instant::now(),
        })
    }

    /// A number from 0 to 1 that wanders, but the same way every time.
    fn wander(&self, speed: f32) -> f32 {
        let t = self.beat as f32 * speed;
        (0.5 + 0.3 * t.sin() + 0.2 * (t * 2.7 + 1.0).sin()).clamp(0.0, 1.0)
    }
}

impl Host for Stand {
    fn ask(&mut self, ask: Ask, answers: &mut Vec<Event>) {
        match ask {
            Ask::Peak => {
                self.beat += 1;
                answers.push(Event::Peak(0.25 + 0.75 * self.wander(1.9)));
            }
            Ask::Media(press) => {
                match press {
                    Press::PlayPause => self.playing = !self.playing,
                    Press::Shuffle => self.controls.shuffle = self.controls.shuffle.map(|on| !on),
                    Press::Repeat(repeat) => self.controls.repeat = Some(repeat),
                    Press::Previous | Press::Next => answers.push(at(Duration::ZERO)),
                }
                answers.push(self.playback());
            }
            Ask::Stat(paths) => {
                for path in paths {
                    let size = size_of(&path);
                    let is_picture = path
                        .extension()
                        .is_some_and(|ext| ext == "png" || ext == "jpg" || ext == "mp4");
                    answers.push(Event::Stat(vec![(path.clone(), size == 0, Some(size))]));
                    if is_picture {
                        answers.push(Event::Thumbnail(path, sunset(216, 144, size as f32)));
                    }
                }
            }
            Ask::Sample => {
                self.beat += 1;
                self.busy += (self.wander(0.9) * 60.0) as u64;
                let beat = u64::from(self.beat);
                let gigabyte = 1 << 30;
                let traffic =
                    (0..self.beat).fold(0, |sum, at| sum + 90_000 + u64::from(at % 7) * 160_000);
                answers.push(Event::Kit(kits::Event::Reading(Reading {
                    cpu: Some(CpuTimes {
                        idle: beat * 100 - self.busy,
                        kernel: beat * 100,
                        user: 0,
                    }),
                    memory: Some(Capacity {
                        total: 16 * gigabyte,
                        available: 7 * gigabyte,
                    }),
                    disk: Some(Capacity {
                        total: 512 * gigabyte,
                        available: 190 * gigabyte,
                    }),
                    traffic: Some(Traffic {
                        received: traffic,
                        sent: traffic / 5,
                    }),
                })));
            }
            Ask::Entries => {
                answers.push(Event::Launcher(launcher::Event::Entries(apps::entries())))
            }
            Ask::Icons(ids) => {
                let icons = ids
                    .into_iter()
                    .filter_map(|id| Some((id.clone(), apps::icon(&id)?)));
                answers.extend(
                    icons.map(|(id, icon)| Event::Launcher(launcher::Event::Icon(id, icon))),
                );
            }
            Ask::FindFiles(search) => {
                let found = apps::files(&search);
                answers.push(Event::Launcher(launcher::Event::Files(search, found)));
            }
            Ask::Launch(..) | Ask::Command(_) | Ask::CopyText(_) | Ask::CopyFiles(_) => {}
            Ask::ClipPictures(all) => {
                let made = all
                    .into_iter()
                    .filter_map(|of| Some((of.clone(), apps::picture(&of)?)));
                answers.extend(
                    made.map(|(of, made)| Event::Clipboard(clipboard::Event::Picture(of, made))),
                );
            }
            Ask::Paste(_) | Ask::Copy(_) | Ask::Store(_) => {}
            Ask::Rates | Ask::Keep(..) | Ask::Keys(_) => {}
            Ask::Run(job) => self.work.run(&job, Instant::now()),
            Ask::Rename(from, name) => {
                let to = from.with_file_name(name);
                answers.push(Event::Stash(stash::Event::Renamed(from, Ok(to))));
            }
            Ask::StopRun => self.work.stop(Instant::now()),
            Ask::Clip(path) => answers.push(work::clip(path)),
            Ask::PickFiles => {
                let more = PathBuf::from("/home/me/Mountain hut.png");
                answers.push(Event::Transform(transform::Event::Picked(vec![more])));
            }
            Ask::Seek(_)
            | Ask::OpenPath(_)
            | Ask::ShowInFolder(_)
            | Ask::DragOut(_)
            | Ask::Zip(_)
            | Ask::SaveStash(_)
            | Ask::SaveLedge(_)
            | Ask::SaveSetting(..)
            | Ask::Chime
            | Ask::KeepAwake(_) => {}
        }
    }

    fn due(&mut self, now: Instant, answers: &mut Vec<Event>) -> Option<Instant> {
        self.work.due(now, answers)
    }
}

pub fn size_of(path: &Path) -> u64 {
    let file = FILES.iter().find(|(name, _)| path.ends_with(name));
    file.map_or(48_213, |(_, size)| *size)
}

fn at(position: Duration) -> Event {
    Event::Media(Media::Timeline(Some(Timeline {
        position,
        length: SONG,
        at: Instant::now(),
    })))
}

const FILES: [(&str, u64); 6] = [
    ("Beach sunset.jpg", 2_480_000),
    ("Trip budget.xlsx", 18_400),
    ("notes.txt", 360),
    ("Project", 0),
    ("Interview.mp4", 84_200_000),
    ("Cover art.png", 912_000),
];

fn files() -> Vec<PathBuf> {
    FILES
        .iter()
        .map(|(name, _)| PathBuf::from("/home/me").join(name))
        .collect()
}

fn pictures() -> Vec<PathBuf> {
    let files = files();
    vec![files[0].clone(), files[5].clone()]
}

/// What the stand-in system has to say for itself before anyone touches it.
pub fn settle_in(breve: &mut Breve) {
    let stand = Stand::new();
    if let Some(time) = apps::time() {
        breve.hear(Event::Time(time));
    }
    breve.hear(Event::Media(Media::Track(Track::new(
        "Halcyon Days",
        "Nora Vale",
    ))));
    breve.hear(stand.playback());
    breve.hear(at(Duration::from_secs(74)));
    breve.hear(Event::Art(Some(cover())));
    breve.hear(Event::Kit(kits::Event::Today(
        Date::new(2026, 12, 31),
        Weekday::Monday,
    )));
    breve.hear(Event::Clipboard(clipboard::Event::Kept(apps::copies())));
    let hour = |hour, temperature, condition| Hour {
        hour,
        temperature,
        condition,
        is_day: hour < 17,
    };
    breve.hear(Event::Kit(kits::Event::Weather(Ok(Forecast {
        temperature: 41,
        condition: Condition::PartlyCloudy,
        is_day: true,
        high: 44,
        low: 31,
        hours: vec![
            hour(14, 43, Condition::PartlyCloudy),
            hour(15, 42, Condition::Cloudy),
            hour(16, 39, Condition::Rain),
            hour(17, 36, Condition::Clear),
        ],
    }))));
}

type Say = fn() -> Vec<Event>;

/// What each key has the system say.
pub fn keys() -> [(&'static str, Say); 12] {
    [
        ("j", || vec![Event::Stash(stash::Event::Shaken)]),
        ("i", || vec![Event::Dropped(pictures())]),
        ("o", || vec![Event::Dropped(vec![files().swap_remove(4)])]),
        ("v", || {
            vec![Event::Volume {
                level: 0.62,
                muted: false,
            }]
        }),
        ("m", || {
            vec![Event::Volume {
                level: 0.62,
                muted: true,
            }]
        }),
        ("b", || vec![Event::Brightness(0.4)]),
        ("p", || {
            let power = |plugged| {
                Event::Power(Power {
                    percent: 64,
                    plugged,
                })
            };
            vec![power(false), power(true)]
        }),
        ("c", || {
            vec![Event::Lock(Lock {
                key: LockKey::Caps,
                on: true,
            })]
        }),
        ("h", || {
            let (name, form) = ("Studio Buds".into(), Form::Buds);
            vec![Event::Glance(
                Key::Device("buds".into()),
                Glance::Connected {
                    name,
                    form,
                    power: None,
                },
            )]
        }),
        ("d", || {
            let glance = Glance::Downloading {
                name: "fedora-44.iso".into(),
                bytes: 734_003_200,
            };
            vec![Event::Glance(Key::Download(1), glance)]
        }),
        ("f", || {
            vec![Event::Dropped(files().into_iter().take(4).collect())]
        }),
        ("g", || vec![Event::Dropped(files())]),
    ]
}

/// A made-up picture: `paint` gives each pixel's red, green and blue, 0 to 1, for where it is.
pub fn paint(width: u32, height: u32, paint: impl Fn(f32, f32) -> [f32; 3]) -> Picture {
    let mut bgra = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let at = (
                (x as f32 + 0.5) / width as f32,
                (y as f32 + 0.5) / height as f32,
            );
            // Ordered noise, or a soft sky shows its 256 steps as bands.
            let grain = ((x * 37 + y * 91) ^ (x * y * 13)) % 64;
            let level = |c: f32| (c.clamp(0.0, 1.0) * 254.0 + grain as f32 / 64.0) as u8;
            let [r, g, b] = paint(at.0, at.1).map(level);
            bgra.extend([b, g, r, 255]);
        }
    }
    Picture {
        width,
        height,
        bgra: Arc::from(bgra),
    }
}

pub fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// How much of a soft disc at `centre` covers the point.
pub fn disc((x, y): (f32, f32), centre: (f32, f32), radius: f32, soft: f32) -> f32 {
    ((radius - (x - centre.0).hypot(y - centre.1)) / soft + 0.5).clamp(0.0, 1.0)
}

fn cover() -> Picture {
    paint(192, 192, |x, y| {
        let night = mix([0.07, 0.12, 0.30], [0.16, 0.10, 0.34], y);
        let sun = mix(
            night,
            [0.98, 0.42, 0.30],
            disc((x, y), (0.62, 0.40), 0.24, 0.01),
        );
        let hill = 0.72 + 0.06 * (x * 7.0).sin();
        mix(sun, [0.05, 0.07, 0.18], (y - hill) * 96.0)
    })
}

pub fn sunset(width: u32, height: u32, seed: f32) -> Picture {
    let lean = (seed * 0.37).sin() * 0.2;
    paint(width, height, move |x, y| {
        let sky = mix([0.28, 0.32, 0.62], [0.98, 0.62, 0.44], y * 1.5 + lean);
        let sun = mix(
            sky,
            [1.0, 0.92, 0.72],
            disc((x * 1.5, y), (0.95, 0.52), 0.13, 0.02),
        );
        mix(sun, [0.18, 0.20, 0.38], (y - 0.7) * 72.0)
    })
}

/// Hills at dusk, with enough light and edge in it for glass to show.
pub fn wallpaper() -> Pixels {
    let picture = paint(960, 560, |x, y| {
        let sky = mix([0.20, 0.33, 0.62], [0.96, 0.66, 0.52], y * 1.35);
        let glow = disc((x * 1.71, y), (1.18, 0.34), 0.10, 0.006);
        let halo = disc((x * 1.71, y), (1.18, 0.34), 0.0, 0.9);
        let mut color = mix(
            mix(sky, [1.0, 0.86, 0.66], halo * 0.9),
            [1.0, 0.96, 0.86],
            glow,
        );
        let hills = [
            (0.50, 0.060, 3.1, 0.4, [0.52, 0.42, 0.60]),
            (0.62, 0.050, 4.3, 2.0, [0.34, 0.31, 0.52]),
            (0.75, 0.045, 5.9, 4.1, [0.18, 0.19, 0.38]),
            (0.88, 0.035, 8.2, 1.2, [0.08, 0.10, 0.24]),
        ];
        for (line, height, often, shift, hill) in hills {
            let ridge = line + height * ((x * often + shift).sin() + 0.4 * (x * often * 2.3).sin());
            color = mix(color, hill, (y - ridge) * 280.0);
        }
        color
    });
    Pixels::new(picture.width, picture.height, 1.0, picture.bgra.to_vec())
}
