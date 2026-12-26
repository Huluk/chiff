//! What chiff's interfaces to other languages share: sounds, sessions and
//! tracks read from JSON, plans and notes written as JSON, and the codes of
//! errors. The JSON is described in doc/c-interface.md.

use chiff::{Data, Plan, Renderer, Samples, Session, Sound, Track, improvise::RubatoStyle};

pub mod failure;
mod request;
mod written;

pub use failure::{Failure, Place};
pub use request::Request;
pub use written::{left_hand_json, plans_json, right_hand_json};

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

/// Reads one track, as a piece of it alone: a key's error is in track 0.
pub fn track(json: &str) -> Result<Track, Failure> {
    request::track::parse_track(json).map_err(|e| in_track(Some(0), e))
}

/// Reads the tracks of one piece from their JSON array.
pub fn tracks(json: &str) -> Result<Vec<Track>, Failure> {
    request::track::parse_tracks(json).map_err(|(track, e)| in_track(track, e))
}

/// Plans the tracks of one piece under `session`.
pub fn plan(session: &Session, tracks: &[Track]) -> Result<Vec<Plan>, Failure> {
    session.plan_all(tracks).map_err(|e| Failure::planning(&e))
}

/// Reads how a rubato is played.
pub fn rubato_style(json: &str) -> Result<RubatoStyle, Failure> {
    request::track::parse_rubato_style(json).map_err(|e| Failure::bad_json(format!("style: {e}")))
}

/// JSON not of its shape has no place.
fn in_track(track: Option<usize>, error: request::ReadError) -> Failure {
    match (track, &error) {
        (Some(track), request::ReadError::Key { .. }) => Failure::from(error).in_track(track),
        _ => Failure::from(error),
    }
}
