//! The recipe of the rooms of chiff's timeline: how long each takes to die
//! away, by octave, from recordings of a click in it.
//!
//! How loud a room is against the sound itself its recordings do not tell, as
//! nobody knows how loud their clicks were on their own: that is chosen by ear,
//! one number for each room, and spread over the octaves by how long they last.

use chiff::tuning::room as tuning;
use chiff::{InstrumentKind, RoomKind};
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{Context, Corpus, Fields, Recipe};
use chiff_tune::{Error, Result};
use decay::BANDS;
use std::fmt::Write;
use std::path::Path;

pub mod decay;
pub mod listen;

/// The rooms: their name in the manifests' `singer` column and in chiff.
pub const ROOMS: [(&str, RoomKind); 3] = [
    ("small", RoomKind::Small),
    ("hall", RoomKind::Hall),
    ("church", RoomKind::Church),
];

/// How long a room lasts whose level is the one chosen, in s.
const USUAL: f64 = 2.0;

/// The rooms' recipe.
pub struct RoomsRecipe;

/// One room.
#[derive(Debug, Clone)]
struct Tuned {
    name: &'static str,
    /// How long it takes to fall by 60 dB in each of [`BANDS`], in s.
    decay: Vec<f64>,
    /// How much comes back in each, in dB against the sound itself.
    late_db: Vec<f64>,
    /// `decay` as measured: on the recordings, or on what chiff gives back of a
    /// click.
    rings: Vec<f64>,
}

/// Every room of [`ROOMS`].
#[derive(Debug, Clone)]
pub struct Rooms(Vec<Tuned>);

impl Fields for Rooms {
    fn fields(&self) -> Vec<(String, f64)> {
        let of = |room: &Tuned| {
            let named = [
                ("decay", &room.decay),
                ("late_db", &room.late_db),
                ("rings", &room.rings),
            ];
            let named = named.map(|(name, values)| {
                let values = values.iter().zip(BANDS);
                let fields = values.map(|(v, hz)| (format!("{name}.{}.{hz}", room.name), *v));
                fields.collect::<Vec<_>>()
            });
            named.concat()
        };
        self.0.iter().flat_map(of).collect()
    }
}

/// `value` to `digits` after the point.
fn rounded(value: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    (value * scale).round() / scale
}

/// The median of `measured` in each octave, of an even count the mean of the
/// two middle ones; none of nothing.
fn medians<'a>(measured: impl Iterator<Item = &'a Vec<f64>> + Clone) -> Option<Vec<f64>> {
    let of = |band| {
        let mut values: Vec<f64> = measured.clone().map(|d| d[band]).collect();
        values.sort_by(f64::total_cmp);
        let n = values.len();
        (n > 0).then(|| (values[(n - 1) / 2] + values[n / 2]) / 2.0)
    };
    (0..BANDS.len()).map(of).collect()
}

/// How long what chiff gives back of a click takes to die away in `kind`.
fn own(kind: RoomKind) -> Vec<f64> {
    const RATE: u32 = 48_000;
    let (left, right) = tuning::after_a_click(kind, RATE);
    let measured = [left, right].map(|samples| {
        // As a recording: the click before it, and some silence after.
        let mut samples = samples;
        samples[0] = 1.0;
        samples.resize(samples.len() * 5 / 4, 0.0);
        let audio = Audio {
            samples,
            rate: RATE,
        };
        decay::decays(&audio).expect("chiff's rooms die away")
    });
    medians(measured.iter()).expect("two sides")
}

impl Recipe for RoomsRecipe {
    const NAME: &'static str = "rooms";
    const INSTRUMENT: Option<InstrumentKind> = None;
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "crates/chiff/src/timeline/room/recorded.rs";
    /// The decays of each channel.
    type Measured = Vec<Vec<f64>>;
    type Tuned = Rooms;

    fn corpora(&self) -> Vec<&'static str> {
        vec!["empty-apartment", "kajahdus-konsa", "kalvtrask-church"]
    }

    fn measure(&self, file: &Path, _: &Row, _: &Corpus<'_>) -> Result<Option<Vec<Vec<f64>>>> {
        let channels = Audio::read_channels(file)?;
        let decays: Result<_> = channels.iter().map(decay::decays).collect();
        decays.map(Some)
    }

    fn columns(&self) -> Vec<String> {
        BANDS.map(|hz| format!("decay_s.{hz}")).to_vec()
    }

    fn lines(&self, channels: &Vec<Vec<f64>>, _: &Row) -> Vec<Vec<String>> {
        let line = |decays: &Vec<f64>| decays.iter().map(|d| format!("{d:.2}")).collect();
        channels.iter().map(line).collect()
    }

    fn fit(&self, data: &Selection<'_, Vec<Vec<f64>>>, cx: &Context<'_>) -> Result<Fitted<Rooms>> {
        let room = |(name, _): (&'static str, RoomKind)| {
            let of = data.items().iter();
            let of = of.filter(|m| m.row.singer.as_deref() == Some(name));
            let rings = medians(of.flat_map(|m| &m.value))
                .ok_or_else(|| Error::new(format!("{name}: no recording")))?;
            let level = cx.inputs.fixed(&format!("level_db.{name}"))?.number()?;
            let decay: Vec<f64> = rings.iter().map(|&d| rounded(d, 2)).collect();
            // What comes back at each moment is as loud in every octave.
            let late = |d: &f64| rounded(level + 10.0 * (d / USUAL).log10(), 1);
            Ok(Tuned {
                name,
                late_db: decay.iter().map(late).collect(),
                decay,
                rings,
            })
        };
        let rooms: Result<_> = ROOMS.into_iter().map(room).collect();
        Ok(data.fitted(Rooms(rooms?)))
    }

    fn shipped(&self) -> Rooms {
        let room = |(name, kind)| {
            let (decay, late_db) = tuning::recorded(kind);
            Tuned {
                name,
                decay: decay.to_vec(),
                late_db: late_db.to_vec(),
                rings: own(kind),
            }
        };
        Rooms(ROOMS.into_iter().map(room).collect())
    }

    fn emit(&self, rooms: &Rooms) -> String {
        let mut text = String::from(
            "/// How many octaves are measured, from 125 Hz to 8 kHz.
pub(super) const BANDS: usize = 7;

/// How a room rings, by octave.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Recorded {
    /// How long it takes to fall by 60 dB, in s.
    pub(crate) decay: [f64; BANDS],
    /// How much comes back, in dB against the sound itself, if it came back at
    /// once.
    pub(crate) late_db: [f64; BANDS],
}
",
        );
        for room in &rooms.0 {
            let _ = write!(
                text,
                "\npub(super) const {}: Recorded = Recorded {{\n    decay: {:?},\n    late_db: {:?},\n}};\n",
                room.name.to_uppercase(),
                room.decay,
                room.late_db
            );
        }
        text
    }

    fn report(&self, fit: &Fitted<Rooms>, _: &Selection<'_, Vec<Vec<f64>>>) -> Result<String> {
        let mut text = String::from("# How long the rooms ring, in s\n\n| room |");
        for hz in BANDS {
            let _ = write!(text, " {hz} Hz |");
        }
        text += "\n|---|";
        text += &"---|".repeat(BANDS.len());
        for (of, rooms) in [("recorded", fit.value()), ("chiff", &self.shipped())] {
            for room in &rooms.0 {
                let _ = write!(text, "\n| {}, {of} |", room.name);
                for decay in &room.rings {
                    let _ = write!(text, " {decay:.2} |");
                }
            }
        }
        Ok(text + "\n")
    }
}
