//! Analysis by synthesis: renders voice notes on request. Reads one request
//! per line from stdin (key=value words), answers "OK n" and n f32 LE samples
//! on stdout, or "ERR text". Local tool for the knob study; not for merging.

mod measure;

use std::io::{BufRead, Read, Write};

use chiff::{
    Instrument, Micros, Note, Renderer, Singer, Sound, Voice, VoicePreview, Vowel, VowelFormants,
    VowelSet,
};

fn parse(line: &str) -> Result<std::collections::HashMap<String, String>, String> {
    let mut map = std::collections::HashMap::new();
    for word in line.split_whitespace() {
        let (k, v) = word.split_once('=').ok_or(format!("bad word {word}"))?;
        map.insert(k.to_string(), v.to_string());
    }
    Ok(map)
}

fn num(map: &std::collections::HashMap<String, String>, key: &str) -> Result<Option<f64>, String> {
    map.get(key)
        .map(|v| v.parse::<f64>().map_err(|e| format!("{key}: {e}")))
        .transpose()
}

fn build(map: &std::collections::HashMap<String, String>) -> Result<(Sound, u32), String> {
    let mut probe = chiff::voice_probe::Probe::default();
    macro_rules! p {
        ($key:literal, $field:ident) => {
            if let Some(v) = num(map, $key)? {
                probe.$field = v;
            }
        };
    }
    p!("pflutter", flutter);
    p!("pdrift", drift);
    p!("pjitter", jitter);
    p!("pshimmer", shimmer);
    p!("pvtilt", vibrato_tilt);
    p!("pwander", wander);
    p!("popening", opening);
    p!("pbw", bandwidth);
    p!("pbw1", bandwidth1);
    p!("pfund", fundamental_share);
    p!("ppuff", puff_db);
    p!("pjpuff", jitter_puff);
    p!("pfc", source_fc);
    p!("pocents", onset_cents);
    p!("poglide", onset_glide_ms);
    p!("phead", head_mode);
    p!("pbrule", breath_rule);
    p!("punrule", unsteady_rule);
    p!("phf1", head_f1);
    probe.wide = num(map, "pwide")?.unwrap_or(0.0) > 0.5;
    chiff::voice_probe::set(probe);
    let rate = num(map, "rate")?.unwrap_or(44100.0) as u32;
    let hz = num(map, "hz")?.ok_or("hz")?;
    let ms = num(map, "ms")?.ok_or("ms")?;
    let seed = num(map, "seed")?.unwrap_or(0.0) as u64;
    let mut singer = match map.get("sex").map(String::as_str) {
        Some("male") => Singer::male(),
        _ => Singer::female(),
    };
    if let Some(v) = num(map, "fscale")? {
        singer = singer.formant_scale(v);
    }
    if let Some(v) = num(map, "f2scale")? {
        singer = singer.f2_scale(v);
    }
    if let Some(v) = num(map, "closing")? {
        singer = singer.closing(v);
    }
    if let Some(v) = num(map, "tilt")? {
        singer = singer.tilt_db(v);
    }
    if let Some(v) = num(map, "h1")? {
        singer = singer.h1_boost_db(v);
    }
    if let Some(v) = num(map, "breath")? {
        singer = singer.breath(v);
    }
    if let Some(v) = num(map, "vrate")? {
        singer = singer.vibrato_rate(v);
    }
    if let Some(v) = num(map, "vdepth")? {
        singer = singer.vibrato_depth(v);
    }
    if let Some(v) = num(map, "attack")? {
        singer = singer.attack(Micros::from_millis(v.round() as i64));
    }
    let vowel = match map.get("vowel").map(String::as_str) {
        Some("a") => Vowel::A,
        Some("e") => Vowel::E,
        Some("i") => Vowel::I,
        Some("o") => Vowel::O,
        Some("u") => Vowel::U,
        Some("f") => {
            let mut f = VowelFormants::new(
                num(map, "f1")?.ok_or("f1")?,
                num(map, "f2")?.ok_or("f2")?,
            );
            if let Some(f3) = num(map, "f3")? {
                f = f.f3(f3);
            }
            Vowel::Formants(f)
        }
        _ => return Err("vowel".into()),
    };
    let set = match map.get("set").map(String::as_str) {
        Some("classical") => VowelSet::Classical,
        _ => VowelSet::Contemporary,
    };
    let mut voice = Voice::new(singer)
        .phone(vowel)
        .vowel_set(set)
        .vibrato(num(map, "vshare")?.unwrap_or(0.0))
        .preview(VoicePreview::default().high_band(num(map, "highband")?.unwrap_or(0.0) > 0.5));
    if let Some(a) = num(map, "approach")? {
        voice = voice.approach_for(Micros::from_millis(a.round() as i64));
    }
    let note = Note::new(
        Instrument::Voice(voice),
        hz,
        Micros::from_millis(ms.round() as i64),
    )
    .seed(seed);
    Ok((Sound::Note(note), rate))
}

const SCALARS: [&str; 11] = ["gain_db", "d_env", "d_harm", "d_noise", "d_mod_old", "d_mod", "res_rate", "d_onset", "res_crest", "d_fine", "total"];

fn main() {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    let mut renderers: std::collections::HashMap<u32, Renderer> = Default::default();
    let mut meter = measure::Measure::new();
    let mut refs: std::collections::HashMap<String, measure::Feats> = Default::default();
    for line in stdin.lock().lines() {
        let line = line.unwrap();
        if line.trim().is_empty() {
            continue;
        }
        if let Some(path) = line.trim().strip_prefix("load=") {
            match measure::load(path) {
                Ok(r) => {
                    refs = r;
                    writeln!(out, "OK 0").unwrap();
                }
                Err(e) => writeln!(out, "ERR {e}").unwrap(),
            }
            out.flush().unwrap();
            continue;
        }
        let map = parse(&line);
        let target = map.as_ref().ok().and_then(|m| m.get("measure").cloned());
        let result = map.and_then(|m| build(&m)).and_then(|(sound, rate)| {
            if !renderers.contains_key(&rate) {
                renderers.insert(rate, Renderer::new(rate).map_err(|e| format!("{e:?}"))?);
            }
            renderers
                .get_mut(&rate)
                .unwrap()
                .render(&sound)
                .map(|s| (s.samples, rate))
                .map_err(|e| format!("{e:?}"))
        });
        match (result, target) {
            (Ok((samples, rate)), Some(id)) => {
                let Some(reference) = refs.get(&id) else {
                    writeln!(out, "ERR no reference {id}").unwrap();
                    out.flush().unwrap();
                    continue;
                };
                let pad = (0.1 * rate as f64) as usize;
                let mut x = vec![0.0; pad];
                x.extend(samples.iter().map(|&s| s as f64));
                x.extend(std::iter::repeat_n(0.0, pad));
                let measured = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| meter.features(&x, rate as f64))).unwrap_or(None);
                match measured {
                    Some(f) => writeln!(out, "DIST {}", measure::json(&meter.distance(reference, &f), &SCALARS)).unwrap(),
                    None => writeln!(out, "DIST null").unwrap(),
                }
            }
            (Ok((samples, _)), None) => {
                writeln!(out, "OK {}", samples.len()).unwrap();
                let mut bytes = Vec::with_capacity(samples.len() * 4);
                for s in &samples {
                    bytes.extend_from_slice(&s.to_le_bytes());
                }
                out.write_all(&bytes).unwrap();
            }
            (Err(e), _) => writeln!(out, "ERR {}", e.replace('\n', " ")).unwrap(),
        }
        out.flush().unwrap();
    }
    let _ = std::io::stdin().read(&mut []);
}
