//! C interface to chiff.
//!
//! `include/chiff.h` declares these functions for C; it is written by
//! hand and must be kept in step with this file.

use std::any::Any;
#[cfg(test)]
use std::cell::Cell;
use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_int};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;

use chiff::{Data, Error, InstrumentKind, Renderer, Sound, revision};

mod plans;
mod request;
mod timeline;

pub use plans::{ChiffErrorPlace, ChiffPlans, ChiffSession};
pub use timeline::{ChiffAudio, ChiffMixer, ChiffTimeline};

/// Measured data for the renderer: null, or what `chiff_organ_data`
/// returns.
#[repr(C)]
pub struct ChiffData {
    _private: [u8; 0],
}

/// Samples rendered by `chiff_render`, owned by chiff until passed to
/// `chiff_free`.
#[repr(C)]
pub struct ChiffSamples {
    pub samples: *mut f32,
    pub len: usize,
}

macro_rules! codes {
    ($($(#[$doc:meta])* $name:ident = $value:literal,)*) => {
        $($(#[$doc])* const $name: c_int = $value;)*
        /// Every code with its name in `include/chiff.h`.
        #[cfg(test)]
        const CODES: &[(&str, c_int)] = &[$((stringify!($name), $name)),*];
    };
}

codes! {
    CHIFF_OK = 0,
    /// `json` or `out` is null.
    CHIFF_ERROR_NULL_ARGUMENT = 1,
    /// `data` is neither null nor `chiff_organ_data()`.
    CHIFF_ERROR_INVALID_DATA = 2,
    CHIFF_ERROR_INVALID_UTF8 = 3,
    /// Not JSON, or not a request of the shape doc/c-interface.md gives.
    CHIFF_ERROR_BAD_JSON = 4,
    /// chiff panicked: a bug.
    CHIFF_ERROR_PANIC = 5,
    CHIFF_ERROR_INVALID_SAMPLE_RATE = 6,
    CHIFF_ERROR_INVALID_PITCH = 7,
    CHIFF_ERROR_INVALID_LENGTH = 8,
    CHIFF_ERROR_INVALID_ONSET = 9,
    CHIFF_ERROR_ACCENT_OUT_OF_RANGE = 10,
    CHIFF_ERROR_INVALID_SPREAD = 11,
    CHIFF_ERROR_MISSING_DATA = 12,
    CHIFF_ERROR_UNSUPPORTED = 13,
    /// An error of a newer chiff that this interface has no code for yet.
    CHIFF_ERROR_OTHER = 14,
    /// An accent's `boost_db` that is not finite, or above 48 dB.
    CHIFF_ERROR_INVALID_BOOST = 15,
    /// A flute's or a voice's `vibrato` not in 0..=1 (NaN included).
    CHIFF_ERROR_INVALID_VIBRATO = 16,
    /// An organ drawing no stops.
    CHIFF_ERROR_INVALID_REGISTRATION = 17,
    // Unstable, as the voice: what 18 to 20 refuse may change in any
    // release; their numbers are reserved.
    /// A voice's singer with a field outside the box the voice is tested
    /// over.
    CHIFF_ERROR_INVALID_SINGER = 18,
    /// A voice's vowel whose formants lie outside 50 Hz to 10 kHz or do
    /// not rise as its singer sings them.
    CHIFF_ERROR_INVALID_VOWEL = 19,
    /// A voice's `approach_for` below 0.
    CHIFF_ERROR_INVALID_APPROACH = 20,
    // Unstable, as the key: what 21 refuses may change in any release.
    /// A note's or a run's step's `key` outside 0..=127.
    CHIFF_ERROR_INVALID_KEY = 21,
    // Unstable, as level 2: what 22 to 32 refuse may change in any
    // release; their numbers are reserved.
    /// A session's A4 outside 220 to 880 Hz.
    CHIFF_ERROR_INVALID_A4 = 22,
    /// A session's tuning: a Scala text not read, an offset not finite.
    CHIFF_ERROR_INVALID_TUNING = 23,
    /// An event's start before 0.
    CHIFF_ERROR_INVALID_START = 24,
    /// An event's or a track's `gain_db` not finite, or above 48 dB.
    CHIFF_ERROR_INVALID_GAIN = 25,
    /// An event's `weight` not in 0..=1.
    CHIFF_ERROR_INVALID_WEIGHT = 26,
    /// An event the track's style does not take: a chord or an overlap in
    /// a melody, a second event of a single.
    CHIFF_ERROR_INVALID_EVENT = 27,
    /// A track or a clip past the plans' count.
    CHIFF_ERROR_INVALID_INDEX = 28,
    /// A buffer not of the clip's samples.
    CHIFF_ERROR_INVALID_BUFFER = 29,
    /// A harmony's `tempo_factor` not finite, or not above 0.
    CHIFF_ERROR_INVALID_TEMPO_FACTOR = 30,
    /// Clips not one per clip of the plan, or one null or too short.
    CHIFF_ERROR_INVALID_CLIP = 31,
    /// Audio with a sample that is NaN or an infinity.
    CHIFF_ERROR_INVALID_AUDIO = 32,
    /// An `emphasis` not in -1..=1, or a chord's not one per note.
    CHIFF_ERROR_INVALID_EMPHASIS = 33,
}

/// A failed call: its code and message.
struct Failure(c_int, String);

thread_local! {
    static LAST_ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

#[cfg(test)]
thread_local! {
    /// Makes this thread's next `render` panic.
    static PANIC_IN_RENDER: Cell<bool> = const { Cell::new(false) };
}

fn fail(code: c_int, message: String) -> c_int {
    LAST_ERROR.with_borrow_mut(|last| *last = message);
    code
}

/// Renders the sound described by `json` at `sample_rate` into `out`.
///
/// Returns `CHIFF_OK` (0) on success, with `out` holding the sound's
/// samples, which the caller passes to `chiff_free` once done with them;
/// a sound of no samples is held as none: a null `samples` field and a
/// `len` of 0. Returns one of the error codes above if `json` or `out`
/// is null, if `data` is neither null nor `chiff_organ_data()` (it is
/// not read), if the request
/// cannot be read or if the sound cannot be rendered (an error of
/// `chiff`); `out`, where not null, then holds no samples. Every call
/// sets this thread's last error message: empty on success.
///
/// # Safety
///
/// - `json` is null or points to a NUL-terminated string that stays
///   unchanged during the call.
/// - `out` is null or points to a `ChiffSamples` writable during the
///   call. What it held before is overwritten, not freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_render(
    json: *const c_char,
    sample_rate: u32,
    data: *const ChiffData,
    out: *mut ChiffSamples,
) -> c_int {
    if out.is_null() {
        return fail(CHIFF_ERROR_NULL_ARGUMENT, "out is NULL".into());
    }
    // SAFETY: out is not null and writable, by the contract above.
    unsafe {
        out.write(ChiffSamples {
            samples: ptr::null_mut(),
            len: 0,
        });
    }
    if json.is_null() {
        return fail(CHIFF_ERROR_NULL_ARGUMENT, "json is NULL".into());
    }
    let Some(data) = data_of(data) else {
        return fail(
            CHIFF_ERROR_INVALID_DATA,
            "data is neither NULL nor chiff_organ_data()".into(),
        );
    };
    // SAFETY: json is not null and NUL-terminated, by the contract above.
    let json = unsafe { CStr::from_ptr(json) };
    let samples = match guarded(|| render(json, sample_rate, data)) {
        Ok(samples) => samples,
        Err(code) => return code,
    };
    if samples.is_empty() {
        return CHIFF_OK;
    }
    let len = samples.len();
    let samples = Box::into_raw(samples.into_boxed_slice()).cast::<f32>();
    // SAFETY: as above.
    unsafe { out.write(ChiffSamples { samples, len }) };
    CHIFF_OK
}

/// Each instrument by its name in a request.
const KINDS: [(&str, InstrumentKind); 11] = [
    ("plain_tone", InstrumentKind::PlainTone),
    ("piano", InstrumentKind::Piano),
    ("harp", InstrumentKind::Harp),
    ("harpsichord", InstrumentKind::Harpsichord),
    ("guitar", InstrumentKind::Guitar),
    ("flute", InstrumentKind::Flute),
    ("clarinet", InstrumentKind::Clarinet),
    ("organ", InstrumentKind::Organ),
    ("claves", InstrumentKind::Claves),
    ("metronome", InstrumentKind::Metronome),
    ("voice", InstrumentKind::Voice),
];

/// The revision of the model of the instrument named `kind` as in a
/// request (`"flute"`), `chiff::revision`: raised whenever its sound
/// changes, so that sounds a caller keeps can be keyed by it. 0 if
/// `kind` is null or names no instrument, and for the organ in a build
/// without the `organ` feature. Leaves the last error as it is.
///
/// # Safety
///
/// `kind` is null or points to a NUL-terminated string that stays
/// unchanged during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_revision(kind: *const c_char) -> u32 {
    if kind.is_null() {
        return 0;
    }
    // SAFETY: not null, and NUL-terminated by the caller's promise.
    let kind = unsafe { CStr::from_ptr(kind) };
    KINDS
        .iter()
        .find(|(name, _)| name.as_bytes() == kind.to_bytes())
        .map_or(0, |&(_, kind)| match kind {
            InstrumentKind::Organ if cfg!(not(feature = "organ")) => 0,
            kind => revision(kind),
        })
}

/// The organ's stops as data for `chiff_render`, or null in a build
/// without the `organ` feature. Static: never freed. Using it means
/// crediting the sources of chiff-organ and sharing its data under
/// CC BY-SA 4.0.
#[unsafe(no_mangle)]
pub extern "C" fn chiff_organ_data() -> *const ChiffData {
    #[cfg(feature = "organ")]
    return ptr::from_ref(&chiff_organ::STOPS).cast();
    #[cfg(not(feature = "organ"))]
    ptr::null()
}

fn data_of(data: *const ChiffData) -> Option<Data> {
    if data.is_null() {
        return Some(Data::default());
    }
    #[cfg(feature = "organ")]
    if data == chiff_organ_data() {
        return Some(chiff_organ::data());
    }
    None
}

fn render(json: &CStr, sample_rate: u32, data: Data) -> Result<Vec<f32>, Failure> {
    #[cfg(test)]
    if PANIC_IN_RENDER.take() {
        panic!("injected");
    }
    let json = json
        .to_str()
        .map_err(|e| Failure(CHIFF_ERROR_INVALID_UTF8, e.to_string()))?;
    let request = request::parse(json).map_err(|e| match e {
        request::ReadError::Json(_) => Failure(CHIFF_ERROR_BAD_JSON, e.to_string()),
        request::ReadError::Key { .. } => Failure(CHIFF_ERROR_INVALID_KEY, e.to_string()),
    })?;
    let samples = Renderer::new(sample_rate)
        .map(|renderer| renderer.with_data(data))
        .and_then(|mut renderer| match &request.sound {
            Sound::Note(note) if request.start_only => renderer.__render_start(note),
            sound => renderer.render(sound),
        })
        .map_err(|e| Failure(code_of(&e), e.to_string()))?;
    Ok(samples.samples)
}

fn code_of(error: &Error) -> c_int {
    match error {
        Error::InvalidSampleRate(_) => CHIFF_ERROR_INVALID_SAMPLE_RATE,
        Error::InvalidPitch { .. } => CHIFF_ERROR_INVALID_PITCH,
        Error::InvalidLength { .. } => CHIFF_ERROR_INVALID_LENGTH,
        Error::InvalidOnset { .. } => CHIFF_ERROR_INVALID_ONSET,
        Error::AccentOutOfRange { .. } => CHIFF_ERROR_ACCENT_OUT_OF_RANGE,
        Error::InvalidSpread { .. } => CHIFF_ERROR_INVALID_SPREAD,
        Error::InvalidBoost { .. } => CHIFF_ERROR_INVALID_BOOST,
        Error::InvalidVibrato { .. } => CHIFF_ERROR_INVALID_VIBRATO,
        Error::MissingData(_) => CHIFF_ERROR_MISSING_DATA,
        Error::Unsupported { .. } => CHIFF_ERROR_UNSUPPORTED,
        Error::InvalidRegistration => CHIFF_ERROR_INVALID_REGISTRATION,
        Error::InvalidSinger { .. } => CHIFF_ERROR_INVALID_SINGER,
        Error::InvalidVowel { .. } => CHIFF_ERROR_INVALID_VOWEL,
        Error::InvalidApproach { .. } => CHIFF_ERROR_INVALID_APPROACH,
        Error::InvalidKey { .. } => CHIFF_ERROR_INVALID_KEY,
        Error::InvalidA4(_) => CHIFF_ERROR_INVALID_A4,
        Error::InvalidTuning { .. } => CHIFF_ERROR_INVALID_TUNING,
        Error::InvalidStart { .. } => CHIFF_ERROR_INVALID_START,
        Error::InvalidGain { .. } => CHIFF_ERROR_INVALID_GAIN,
        Error::InvalidWeight { .. } => CHIFF_ERROR_INVALID_WEIGHT,
        Error::InvalidEvent { .. } => CHIFF_ERROR_INVALID_EVENT,
        Error::InvalidTempoFactor { .. } => CHIFF_ERROR_INVALID_TEMPO_FACTOR,
        Error::InvalidClip { .. } => CHIFF_ERROR_INVALID_CLIP,
        Error::InvalidAudio { .. } => CHIFF_ERROR_INVALID_AUDIO,
        Error::InvalidEmphasis { .. } => CHIFF_ERROR_INVALID_EMPHASIS,
        _ => CHIFF_ERROR_OTHER,
    }
}

/// What `f` gives, a panic caught: its value, with this thread's last
/// error cleared, or the code of its failure, with the message set.
fn guarded<T>(f: impl FnOnce() -> Result<T, Failure>) -> Result<T, c_int> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(value)) => {
            LAST_ERROR.with_borrow_mut(String::clear);
            Ok(value)
        }
        Ok(Err(Failure(code, message))) => Err(fail(code, message)),
        Err(panic) => Err(fail(CHIFF_ERROR_PANIC, panic_message(panic.as_ref()))),
    }
}

fn panic_message(panic: &(dyn Any + Send)) -> String {
    let what = panic
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("no message");
    format!("chiff panicked: {what}")
}

/// Copies this thread's last error message into `buf`, NUL-terminated,
/// cut to at most `cap - 1` bytes at a character boundary; writes
/// nothing if `buf` is null or `cap` is 0. Returns the message's whole
/// length in bytes, without the NUL: the message was cut if that is
/// `cap` or more. The message is UTF-8, empty
/// if the thread's last `chiff_render` succeeded or none ran.
///
/// # Safety
///
/// `buf` is null or points to `cap` bytes writable during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_last_error(buf: *mut c_char, cap: usize) -> usize {
    LAST_ERROR.with_borrow(|message| {
        if !buf.is_null() && cap > 0 {
            let mut len = message.len().min(cap - 1);
            while !message.is_char_boundary(len) {
                len -= 1;
            }
            // SAFETY: buf holds cap > len bytes, by the contract above, and
            // does not overlap the thread's own message.
            unsafe {
                ptr::copy_nonoverlapping(message.as_ptr().cast::<c_char>(), buf, len);
                buf.add(len).write(0);
            }
        }
        message.len()
    })
}

/// Frees the samples `chiff_render` put into `samples` and sets it to
/// hold none (a null `samples` field, a `len` of 0). Does nothing if
/// `samples` is null or holds none: a `ChiffSamples` whose `samples`
/// field is null holds none, whatever its `len` field holds.
///
/// # Safety
///
/// `samples` is null or points to a writable `ChiffSamples` whose
/// `samples` field is either null (its `len` field is then not read and
/// may be uninitialised) or exactly what a successful `chiff_render` put
/// there, with its `len` beside it, not freed since.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_free(samples: *mut ChiffSamples) {
    if samples.is_null() {
        return;
    }
    // SAFETY: samples is not null and its samples field initialised, by
    // the contract above; the len field is not read.
    let held = unsafe { (&raw const (*samples).samples).read() };
    if held.is_null() {
        return;
    }
    // SAFETY: samples holds what chiff_render put there and is writable,
    // by the contract above.
    let len = unsafe {
        samples.replace(ChiffSamples {
            samples: ptr::null_mut(),
            len: 0,
        })
    }
    .len;
    // SAFETY: by the contract above, the pointer and length are those of
    // the boxed slice chiff_render released, not freed since.
    drop(unsafe { Box::from_raw(ptr::slice_from_raw_parts_mut(held, len)) });
}

#[cfg(test)]
mod tests {
    use super::*;
    use chiff::{
        Accent, Chord, Claves, Harp, Harpsichord, Hit, Instrument, Micros, Note, Piano, PlainTone,
        Sound, Strength,
    };
    use std::collections::BTreeMap;
    use std::ffi::CString;
    use std::panic::{self, PanicHookInfo};
    use std::sync::Arc;

    type Hook = Box<dyn Fn(&PanicHookInfo<'_>) + Sync + Send + 'static>;

    thread_local! {
        static SILENT: Cell<bool> = const { Cell::new(false) };
    }

    /// Keeps this thread's panics quiet while it lives; other threads'
    /// panics still reach the hook before it, which it puts back on drop.
    struct SilentPanics(Option<Arc<Hook>>);

    impl SilentPanics {
        fn new() -> SilentPanics {
            let previous = Arc::new(panic::take_hook());
            let hook = Arc::clone(&previous);
            panic::set_hook(Box::new(move |info| {
                if !SILENT.get() {
                    hook(info);
                }
            }));
            SILENT.set(true);
            SilentPanics(Some(previous))
        }
    }

    impl Drop for SilentPanics {
        fn drop(&mut self) {
            SILENT.set(false);
            drop(panic::take_hook());
            if let Some(previous) = self.0.take() {
                let previous = Arc::try_unwrap(previous)
                    .unwrap_or_else(|previous| Box::new(move |info| previous(info)));
                panic::set_hook(previous);
            }
        }
    }

    fn render_c(json: &CStr, sample_rate: u32) -> (c_int, ChiffSamples) {
        render_with(json, sample_rate, ptr::null())
    }

    fn render_with(json: &CStr, sample_rate: u32, data: *const ChiffData) -> (c_int, ChiffSamples) {
        let mut out = ChiffSamples {
            samples: ptr::dangling_mut(),
            len: 7,
        };
        // SAFETY: json is a C string, data null or chiff_organ_data(), out a
        // local.
        let status = unsafe { chiff_render(json.as_ptr(), sample_rate, data, &mut out) };
        (status, out)
    }

    #[test]
    fn renders_the_organ_with_its_data_only() {
        let c4 = c"{\"note\": {\"instrument\": {\"organ\": {}}, \"hz\": 261.63,
            \"length\": 30000}}";
        assert_eq!(render_c(c4, 48_000).0, CHIFF_ERROR_MISSING_DATA);
        let data = chiff_organ_data();
        assert_eq!(data.is_null(), cfg!(not(feature = "organ")));
        #[cfg(feature = "organ")]
        {
            let run = c"{\"run\": {\"instrument\": {\"organ\": {\"touch\": \"detached\"}},
                \"seed\": 3, \"steps\": [{\"note\": {\"hz\": 261.63, \"length\": 30000}},
                {\"note\": {\"hz\": 329.63, \"length\": 30000}}]}}";
            let cases = [
                (
                    c4,
                    Sound::Note(Note::new(
                        Instrument::Organ(chiff::Organ::default()),
                        261.63,
                        Micros(30_000),
                    )),
                ),
                (
                    run,
                    Sound::Run(
                        chiff::Run::new(
                            Instrument::Organ(
                                chiff::Organ::default().touch(chiff::OrganTouch::Detached),
                            ),
                            vec![
                                chiff::Step::note(261.63, Micros(30_000)),
                                chiff::Step::note(329.63, Micros(30_000)),
                            ],
                        )
                        .seed(3),
                    ),
                ),
            ];
            for (json, sound) in cases {
                let (status, mut out) = render_with(json, 48_000, data);
                assert_eq!(status, CHIFF_OK);
                let expected = Renderer::new(48_000)
                    .unwrap()
                    .with_data(chiff_organ::data())
                    .render(&sound)
                    .unwrap();
                // SAFETY: out holds what chiff_render put there.
                let samples = unsafe { std::slice::from_raw_parts(out.samples, out.len) };
                assert_eq!(samples, expected.samples.as_slice());
                // SAFETY: as above, not freed since.
                unsafe { chiff_free(&mut out) };
            }
            let none = c"{\"note\": {\"instrument\": {\"organ\": {\"registration\": []}},
                \"hz\": 261.63, \"length\": 30000}}";
            assert_eq!(
                render_with(none, 48_000, data).0,
                CHIFF_ERROR_INVALID_REGISTRATION
            );
        }
    }

    #[test]
    fn refuses_a_key_outside_0_to_127_when_read() {
        let cases = [
            ("127", CHIFF_OK),
            ("128", CHIFF_ERROR_INVALID_KEY),
            ("256", CHIFF_ERROR_INVALID_KEY),
            ("1.5", CHIFF_ERROR_BAD_JSON),
        ];
        for (key, code) in cases {
            for json in [
                format!(
                    "{{\"note\": {{\"instrument\": {{\"clarinet\": {{}}}}, \"hz\": 440,
                    \"length\": 1000, \"key\": {key}}}}}"
                ),
                format!(
                    "{{\"run\": {{\"instrument\": {{\"clarinet\": {{}}}}, \"steps\": [{{\"note\":
                    {{\"hz\": 440, \"length\": 1000, \"key\": {key}}}}}]}}}}"
                ),
            ] {
                let (status, mut out) = render_c(&CString::new(json.as_str()).unwrap(), 48_000);
                assert_eq!(status, code, "key {key}");
                if code == CHIFF_ERROR_INVALID_KEY {
                    assert!(matches!(
                        request::parse(&json),
                        Err(request::ReadError::Key { .. })
                    ));
                    let at = if json.contains("run") { " at 0" } else { "" };
                    assert_eq!(
                        last_error(),
                        format!("key {key} outside 0..=127 or not tuned{at}")
                    );
                }
                // SAFETY: out holds what chiff_render put there.
                unsafe { chiff_free(&mut out) };
            }
        }
    }

    #[test]
    fn renders_as_the_rust_api_and_frees() {
        let harp = || Instrument::Harp(Harp::default());
        let cases = [
            (
                c"{\"note\": {\"instrument\": {\"plain_tone\": {}}, \"hz\": 261.6255653005986,
                    \"length\": 300000, \"seed\": 5}}",
                Sound::Note(
                    Note::new(
                        Instrument::PlainTone(PlainTone::default()),
                        261.625_565_300_598_6,
                        Micros(300_000),
                    )
                    .seed(5),
                ),
            ),
            (
                c"{\"note\": {\"instrument\": {\"harp\": {}}, \"hz\": 440, \"length\": 30000}}",
                Sound::Note(Note::new(harp(), 440.0, Micros(30_000))),
            ),
            (
                c"{\"note\": {\"instrument\": {\"piano\": {}}, \"hz\": 220, \"length\": 30000}}",
                Sound::Note(Note::new(
                    Instrument::Piano(Piano::default()),
                    220.0,
                    Micros(30_000),
                )),
            ),
            (
                c"{\"note\": {\"instrument\": {\"harpsichord\": {}}, \"hz\": 220, \"length\": 30000}}",
                Sound::Note(Note::new(
                    Instrument::Harpsichord(Harpsichord::default()),
                    220.0,
                    Micros(30_000),
                )),
            ),
            (
                c"{\"chord\": {\"instrument\": {\"harp\": {}}, \"hz\": [220, 330],
                    \"length\": 100000, \"accent\": {\"index\": 1, \"boost_db\": 3}}}",
                Sound::Chord(
                    Chord::new(harp(), vec![220.0, 330.0], Micros(100_000))
                        .accent(Accent::new(1, 3.0)),
                ),
            ),
            (
                c"{\"run\": {\"instrument\": {\"voice\": {\"singer\": {\"base\": \"female\",
                    \"breath\": 0.5}, \"blend\": \"among\"}}, \"seed\": 4, \"steps\": [
                    {\"note\": {\"hz\": 440, \"length\": 60000}},
                    {\"note\": {\"hz\": 494, \"length\": 60000, \"phone\": {\"vowel\": \"o\"}}}]}}",
                Sound::Run(
                    chiff::Run::new(
                        Instrument::Voice(
                            chiff::Voice::new(chiff::Singer::female().breath(0.5))
                                .blend(chiff::VoiceBlend::Among),
                        ),
                        vec![
                            chiff::Step::note(440.0, Micros(60_000)),
                            chiff::Step::sung(
                                494.0,
                                Micros(60_000),
                                chiff::Join::Auto,
                                chiff::Vowel::O,
                            ),
                        ],
                    )
                    .seed(4),
                ),
            ),
            (
                c"{\"hit\": {\"instrument\": {\"claves\": {}}, \"strength\": \"accented\",
                    \"seed\": 2}}",
                Sound::Hit(
                    Hit::new(Instrument::Claves(Claves::default()))
                        .strength(Strength::Accented)
                        .seed(2),
                ),
            ),
        ];
        for (json, sound) in cases {
            let (status, mut out) = render_c(json, 44_100);
            let expected = Renderer::new(44_100)
                .unwrap()
                .render(&sound)
                .unwrap()
                .samples;
            assert_eq!(status, CHIFF_OK, "{json:?}");
            assert!(!expected.is_empty());
            // SAFETY: a successful render's samples and length.
            let got = unsafe { std::slice::from_raw_parts(out.samples, out.len) };
            let bits = |s: &[f32]| s.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
            assert_eq!(bits(got), bits(&expected), "{json:?}");
            // SAFETY: what the render put there, then nothing; then null.
            unsafe {
                chiff_free(&mut out);
                assert!(out.samples.is_null());
                assert_eq!(out.len, 0);
                chiff_free(&mut out);
                chiff_free(ptr::null_mut());
            }
        }
    }

    #[test]
    fn renders_only_the_start_of_a_wind_note_if_asked() {
        let bits = |s: &[f32]| s.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        let mut renderer = Renderer::new(24_000).unwrap();
        for (name, instrument) in [
            ("clarinet", Instrument::Clarinet(chiff::Clarinet::default())),
            ("flute", Instrument::Flute(chiff::Flute::default())),
        ] {
            let note = Note::new(instrument, 440.0, Micros(600_000)).onset(chiff::Onset::Tongued {
                attack_fraction: 0.5,
            });
            let start = renderer.__render_start(&note).unwrap().samples;
            let whole = renderer.render(&Sound::Note(note)).unwrap().samples;
            assert_ne!(bits(&start), bits(&whole), "{name}");
            for (start_only, expected) in [("true", &start), ("false", &whole)] {
                let json = format!(
                    "{{\"note\": {{\"instrument\": {{\"{name}\": {{}}}}, \"hz\": 440,
                        \"length\": 600000, \"onset\": {{\"tongued\": {{\"attack_fraction\": 0.5}}}},
                        \"start_only\": {start_only}}}}}"
                );
                let (status, mut out) = render_c(&CString::new(json).unwrap(), 24_000);
                assert_eq!(status, CHIFF_OK);
                // SAFETY: a successful render's samples and length.
                let got = unsafe { std::slice::from_raw_parts(out.samples, out.len) };
                assert_eq!(bits(got), bits(expected), "{name} {start_only}");
                // SAFETY: what the render put there.
                unsafe { chiff_free(&mut out) };
            }
        }
        let none = c"{\"note\": {\"instrument\": {\"flute\": {}}, \"hz\": 440,
            \"length\": 1, \"start_only\": true}}";
        let (status, mut out) = render_c(none, 24_000);
        assert_eq!(status, CHIFF_OK);
        assert!(out.samples.is_null() && out.len == 0);
        // SAFETY: what the render put there.
        unsafe { chiff_free(&mut out) };
        let piano = c"{\"note\": {\"instrument\": {\"piano\": {}}, \"hz\": 440,
            \"length\": 30000, \"start_only\": true}}";
        assert_eq!(render_c(piano, 24_000).0, CHIFF_ERROR_UNSUPPORTED);
    }

    #[test]
    fn renders_an_empty_sound_as_no_samples() {
        let (status, mut out) = render_c(
            c"{\"note\": {\"instrument\": {\"plain_tone\": {}}, \"hz\": 440, \"length\": 1}}",
            48_000,
        );
        assert_eq!(status, CHIFF_OK);
        assert!(out.samples.is_null() && out.len == 0);
        // SAFETY: what the render put there.
        unsafe { chiff_free(&mut out) };
    }

    #[test]
    fn frees_nothing_and_writes_nothing_for_null_samples() {
        let mut held = ChiffSamples {
            samples: ptr::null_mut(),
            len: 7,
        };
        // SAFETY: a local holding no samples.
        unsafe { chiff_free(&mut held) };
        assert!(held.samples.is_null());
        assert_eq!(held.len, 7);
    }

    pub(crate) fn last_error() -> String {
        // SAFETY: a null buffer, so nothing is written.
        let len = unsafe { chiff_last_error(ptr::null_mut(), 5) };
        let mut buf = vec![1_u8; len + 1];
        // SAFETY: a local of buf.len() bytes.
        assert_eq!(
            unsafe { chiff_last_error(buf.as_mut_ptr().cast(), buf.len()) },
            len
        );
        let message = CStr::from_bytes_with_nul(&buf).unwrap();
        message.to_str().unwrap().to_owned()
    }

    #[test]
    fn fails_with_its_code_and_message_and_no_samples() {
        let note = |hz: &str, length: &str| {
            CString::new(format!(
                "{{\"note\": {{\"instrument\": {{\"plain_tone\": {{}}}}, \"hz\": {hz}, \"length\": {length}}}}}"
            ))
            .unwrap()
        };
        let clarinet =
            c"{\"chord\": {\"instrument\": {\"clarinet\": {}}, \"hz\": [440], \"length\": 1000}}";
        let chord = |rest: &str| {
            CString::new(format!(
                "{{\"chord\": {{\"instrument\": {{\"harp\": {{}}}}, \"length\": 1000, {rest}}}}}"
            ))
            .unwrap()
        };
        let voice = |fields: &str| {
            CString::new(format!(
                "{{\"note\": {{\"instrument\": {{\"voice\": {{{fields}}}}}, \"hz\": 220, \"length\": 1000}}}}"
            ))
            .unwrap()
        };
        let failing = [
            (
                c"".to_owned(),
                48_000,
                CHIFF_ERROR_BAD_JSON,
                "EOF while parsing",
            ),
            (
                c"{".to_owned(),
                48_000,
                CHIFF_ERROR_BAD_JSON,
                "EOF while parsing",
            ),
            (
                c"{\"note\": {}}".to_owned(),
                48_000,
                CHIFF_ERROR_BAD_JSON,
                "missing field",
            ),
            (
                c"\xff".to_owned(),
                48_000,
                CHIFF_ERROR_INVALID_UTF8,
                "invalid utf-8",
            ),
            (
                note("440", "1000"),
                4_000,
                CHIFF_ERROR_INVALID_SAMPLE_RATE,
                "sample rate 4000 Hz outside 8000..=192000",
            ),
            (
                note("30000", "1000"),
                48_000,
                CHIFF_ERROR_INVALID_PITCH,
                "invalid pitch 30000 Hz",
            ),
            (
                note("440", "0"),
                48_000,
                CHIFF_ERROR_INVALID_LENGTH,
                "invalid length 0 µs",
            ),
            (
                clarinet.to_owned(),
                48_000,
                CHIFF_ERROR_UNSUPPORTED,
                "Chord not supported on Clarinet",
            ),
            (
                chord("\"hz\": [220, 330], \"accent\": {\"index\": 2, \"boost_db\": 0}"),
                48_000,
                CHIFF_ERROR_ACCENT_OUT_OF_RANGE,
                "accent on note 2 of a chord of 2",
            ),
            (
                chord("\"hz\": [220, 330], \"accent\": {\"index\": 1, \"boost_db\": 7000}"),
                48_000,
                CHIFF_ERROR_INVALID_BOOST,
                "invalid accent boost 7000 dB",
            ),
            (
                chord("\"hz\": [220, 330], \"spread\": {\"offsets\": [0, -1]}"),
                48_000,
                CHIFF_ERROR_INVALID_SPREAD,
                "invalid spread at 1",
            ),
            (
                chord("\"hz\": [220, 330], \"emphasis\": [0, 1.5]"),
                48_000,
                CHIFF_ERROR_INVALID_EMPHASIS,
                "emphasis not in -1..=1, or not one per note at 1",
            ),
            (
                c"{\"note\": {\"instrument\": {\"piano\": {}}, \"hz\": 440, \"length\": 1000, \"emphasis\": 0.5}}"
                    .to_owned(),
                48_000,
                CHIFF_ERROR_UNSUPPORTED,
                "Emphasis not supported on Piano",
            ),
            (
                c"{\"note\": {\"instrument\": {\"flute\": {\"vibrato\": 1.5}}, \"hz\": 440, \"length\": 1000}}"
                    .to_owned(),
                48_000,
                CHIFF_ERROR_INVALID_VIBRATO,
                "vibrato 1.5 not in 0..=1",
            ),
            (
                voice("\"singer\": {\"base\": \"male\", \"breath\": 4}"),
                48_000,
                CHIFF_ERROR_INVALID_SINGER,
                "singer's breath outside its range",
            ),
            (
                voice(
                    "\"singer\": {\"base\": \"male\"}, \"phone\": {\"vowel\": {\"formants\":
                    {\"f1\": 500, \"f2\": 20000}}}",
                ),
                48_000,
                CHIFF_ERROR_INVALID_VOWEL,
                "invalid vowel formants",
            ),
            (
                voice("\"singer\": {\"base\": \"male\"}, \"approach_for\": -1"),
                48_000,
                CHIFF_ERROR_INVALID_APPROACH,
                "approach sized for -1 µs, below 0",
            ),
        ];
        for (json, rate, code, message) in failing {
            let (status, out) = render_c(&json, rate);
            assert_eq!(status, code, "{json:?}");
            assert!(last_error().contains(message), "{json:?}: {}", last_error());
            assert!(out.samples.is_null() && out.len == 0, "{json:?}");
        }
        let sentinel = || ChiffSamples {
            samples: ptr::dangling_mut(),
            len: 7,
        };
        let tone = note("440", "1000");
        let data = ptr::dangling::<ChiffData>();
        let mut out = sentinel();
        // SAFETY: null json or a non-null data pointer are rejected before
        // either is read; out is a local; a null out is rejected.
        unsafe {
            assert_eq!(
                chiff_render(ptr::null(), 48_000, ptr::null(), &mut out),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert_eq!(last_error(), "json is NULL");
            assert!(out.samples.is_null() && out.len == 0);
            out = sentinel();
            assert_eq!(
                chiff_render(tone.as_ptr(), 48_000, data, &mut out),
                CHIFF_ERROR_INVALID_DATA
            );
            assert_eq!(last_error(), "data is neither NULL nor chiff_organ_data()");
            assert!(out.samples.is_null() && out.len == 0);
            assert_eq!(
                chiff_render(tone.as_ptr(), 48_000, ptr::null(), ptr::null_mut()),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert_eq!(last_error(), "out is NULL");
        }
    }

    #[test]
    fn cuts_the_last_error_at_a_character_and_clears_it_on_success() {
        let (status, _) = render_c(
            c"{\"note\": {\"instrument\": {\"plain_tone\": {}}, \"hz\": 440, \"length\": 0}}",
            48_000,
        );
        assert_eq!(status, CHIFF_ERROR_INVALID_LENGTH);
        let mut buf = [1_u8; 19];
        // SAFETY: locals of the given sizes.
        unsafe {
            assert_eq!(chiff_last_error(buf.as_mut_ptr().cast(), 0), 20);
            assert_eq!(buf, [1; 19]);
            assert_eq!(chiff_last_error(buf.as_mut_ptr().cast(), 19), 20);
        }
        assert_eq!(&buf[..18], b"invalid length 0 \0");
        let (status, mut out) = render_c(
            c"{\"note\": {\"instrument\": {\"plain_tone\": {}}, \"hz\": 440, \"length\": 1000}}",
            48_000,
        );
        assert_eq!(status, CHIFF_OK);
        assert_eq!(last_error(), "");
        // SAFETY: what the render put there.
        unsafe { chiff_free(&mut out) };
    }

    #[test]
    fn fails_with_the_panic_code_and_message_and_no_samples() {
        PANIC_IN_RENDER.set(true);
        let silent = SilentPanics::new();
        let (status, out) = render_c(
            c"{\"note\": {\"instrument\": {\"plain_tone\": {}}, \"hz\": 440, \"length\": 1000}}",
            48_000,
        );
        drop(silent);
        assert_eq!(status, CHIFF_ERROR_PANIC);
        assert_eq!(last_error(), "chiff panicked: injected");
        assert!(out.samples.is_null() && out.len == 0);
    }

    #[test]
    fn codes_the_onset_error_not_reachable_yet() {
        let error = Error::InvalidOnset {
            attack_fraction: 2.0,
            at: None,
        };
        assert_eq!(code_of(&error), CHIFF_ERROR_INVALID_ONSET);
    }

    #[test]
    fn the_header_defines_the_codes() {
        let is_code = |word: &str| {
            word == "CHIFF_OK"
                || word
                    .strip_prefix("CHIFF_ERROR_")
                    .is_some_and(|s| !s.is_empty())
        };
        let header = include_str!("../include/chiff.h");
        let mut defined = BTreeMap::new();
        for line in header.lines() {
            let Some(definition) = line.strip_prefix("#define ") else {
                continue;
            };
            let words: Vec<_> = definition.split_whitespace().collect();
            if !is_code(words[0]) {
                continue;
            }
            let [name, value] = words[..] else {
                panic!("not a code's definition: {line}");
            };
            let value: c_int = value.parse().expect(line);
            assert_eq!(defined.insert(name, value), None, "{name} twice");
        }
        for word in header.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            assert!(
                !is_code(word) || defined.contains_key(word),
                "{word} undefined"
            );
        }
        let table: BTreeMap<_, _> = CODES.iter().copied().collect();
        assert_eq!(defined, table);
    }

    #[test]
    fn gives_the_revision_of_each_instrument_by_its_name_in_a_request() {
        let unknown = c"{\"note\": {\"instrument\": {\"?\": {}}, \"hz\": 1, \"length\": 1}}";
        render_c(unknown, 48_000);
        let error = last_error();
        let named: Vec<String> = KINDS.iter().map(|(name, _)| format!("`{name}`")).collect();
        let listed = format!("expected one of {} at", named.join(", "));
        assert!(error.contains(&listed), "{error}");
        let organ = if cfg!(feature = "organ") { 2 } else { 0 };
        for (name, expected) in [
            (c"plain_tone", 1),
            (c"piano", 1),
            (c"harp", 1),
            (c"harpsichord", 1),
            (c"guitar", 2),
            (c"flute", 3),
            (c"clarinet", 3),
            (c"organ", organ),
            (c"claves", 1),
            (c"metronome", 1),
            (c"voice", 6),
            (c"", 0),
            (c"Flute", 0),
            (c"flute ", 0),
            (c"?", 0),
            (c"\xff", 0),
        ] {
            // SAFETY: a NUL-terminated string.
            assert_eq!(
                unsafe { chiff_revision(name.as_ptr()) },
                expected,
                "{name:?}"
            );
        }
        // SAFETY: null.
        assert_eq!(unsafe { chiff_revision(ptr::null()) }, 0);
        assert_eq!(last_error(), error);
    }

    #[test]
    fn ships_the_notice_of_chiff() {
        assert_eq!(
            include_bytes!("../NOTICE").as_slice(),
            include_bytes!("../../chiff/NOTICE").as_slice(),
        );
    }
}
