//! A session read from JSON.

use chiff::{Data, Error, Session, Tuning, TuningTable};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SessionJson {
    sample_rate: u32,
    #[serde(default = "a4_hz")]
    a4_hz: f64,
    #[serde(default)]
    tuning: Option<TuningJson>,
}

fn a4_hz() -> f64 {
    440.0
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TuningJson {
    Table(TableJson),
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TableJson {
    Equal,
    Twelve([f64; 12]),
    Scala(ScalaJson),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ScalaJson {
    scl: String,
    #[serde(default)]
    kbm: Option<String>,
}

/// Why a session could not be made: JSON not of its shape, or an error
/// of `chiff` (its rate, its Scala text).
pub(crate) enum SessionError {
    Json(serde_json::Error),
    Chiff(Error),
}

/// The table `json` describes, equal temperament for none.
pub(crate) fn table(json: Option<TuningJson>) -> Result<TuningTable, Error> {
    match json {
        None | Some(TuningJson::Table(TableJson::Equal)) => Ok(TuningTable::equal()),
        Some(TuningJson::Table(TableJson::Twelve(offsets))) => Ok(TuningTable::twelve(offsets)),
        Some(TuningJson::Table(TableJson::Scala(scala))) => {
            TuningTable::scala(&scala.scl, scala.kbm.as_deref())
        }
    }
}

/// The session `json` describes, given `data`.
pub(crate) fn session(json: &str, data: Data) -> Result<Session, SessionError> {
    let json: SessionJson = serde_json::from_str(json).map_err(SessionError::Json)?;
    let tuning = table(json.tuning).map_err(SessionError::Chiff)?;
    Ok(Session::new(json.sample_rate)
        .map_err(SessionError::Chiff)?
        .a4(json.a4_hz)
        .tuning(Tuning::Table(tuning))
        .with_data(data))
}
