//! What chiff's interfaces to other languages share: sounds, sessions and
//! tracks read from JSON, notes and MIDI files written as JSON, and the codes of errors.
//! The JSON is described in doc/dev/json.md.

use chiff::{
    Data, Renderer, Room, RoomKind, Samples, Session, Sound, Track, improvise::RubatoStyle,
};

pub mod failure;
mod midi;
mod request;
mod written;

pub use failure::{Failure, Place};
pub use midi::midi_json;
pub use request::Request;
pub use written::{
    chords_json, downbeat, fingerstyle_json, grip_json, key_json, left_hand_json, ornaments_json,
    right_hand_json, strums_json, voicings_json,
};

/// Reads a sound to render; the event of a key's error is the run's step.
pub fn sound(json: &str) -> Result<Request, Failure> {
    Ok(request::parse(json)?)
}

impl Request {
    /// The sound at `sample_rate`, with `data`.
    pub fn render(&self, sample_rate: u32, data: Data) -> Result<Samples, Failure> {
        Renderer::new(sample_rate)
            .map(|renderer| renderer.with_data(data))
            .and_then(|mut renderer| match &self.sound {
                Sound::Note(note) if self.start_only => renderer.__render_start(note),
                sound => renderer.render(sound),
            })
            .map_err(|e| Failure::from(&e))
    }
}

/// Reads a session, given `data`.
pub fn session(json: &str, data: Data) -> Result<Session, Failure> {
    Ok(request::track::session(json, data)?)
}

/// Reads a track; the error of a key or a hand is in track 0, JSON not of its
/// shape has no place.
pub fn track(json: &str) -> Result<Track, Failure> {
    request::track::parse_track(json).map_err(in_track)
}

fn in_track(error: request::ReadError) -> Failure {
    match error {
        request::ReadError::Key { at, .. } => Failure::from(error).in_track(at),
        error => Failure::from(error),
    }
}

/// Reads how a rubato is played.
pub fn rubato_style(json: &str) -> Result<RubatoStyle, Failure> {
    request::track::parse_rubato_style(json).map_err(|e| Failure::bad_json(format!("style: {e}")))
}

/// The room of kind `name`, `small`, `hall` or `church`, `amount` of it heard.
pub fn room(name: &str, amount: f64) -> Result<Room, Failure> {
    let kind = match name {
        "small" => RoomKind::Small,
        "hall" => RoomKind::Hall,
        "church" => RoomKind::Church,
        _ => {
            return Err(Failure::new(
                failure::CHIFF_ERROR_INVALID_ROOM,
                format!("room {name:?} is not small, hall or church"),
            ));
        }
    };
    Ok(Room::new(kind).amount(amount))
}
