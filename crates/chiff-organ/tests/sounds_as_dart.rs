//! The organ against the renders of the Dart implementation it is ported
//! from (`fixtures.txt`, see doc/testing.md): bit for bit on macOS arm64;
//! elsewhere each sample of the full lines within 2^-20, the hashed lines
//! skipped.

use chiff::{
    Instrument, Micros, Note, Organ, OrganStop, OrganTouch, Registration, Renderer, Run, Sound,
    Step,
};

const FIXTURES: &str = include_str!("fixtures.txt");

const BIT_EXACT: bool = cfg!(all(target_os = "macos", target_arch = "aarch64"));

const TOLERANCE: f64 = 1.0 / (1u64 << 20) as f64;

const NAMES: [&str; 8] = [
    "gedackt_8",
    "principal_8",
    "octave_4",
    "quint_2_2_3",
    "superoctave_2",
    "mixture_iv",
    "trumpet_8",
    "oboe_8",
];

fn registration(field: &str) -> Registration {
    let stops: Vec<OrganStop> = field
        .split('+')
        .map(|name| OrganStop::ALL[NAMES.iter().position(|&n| n == name).expect(name)])
        .collect();
    Registration::new(&stops)
}

fn double(field: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(field, 16).expect("hex"))
}

fn sample(field: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(field, 16).expect("hex"))
}

fn fnv(samples: &[f32]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in samples.iter().flat_map(|s| s.to_bits().to_le_bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn matches(got: f32, want: f32) -> bool {
    if BIT_EXACT {
        got.to_bits() == want.to_bits()
    } else {
        (f64::from(got) - f64::from(want)).abs() <= TOLERANCE
    }
}

fn first_miss(got: &[f32], from: usize, want: &[&str]) -> Option<String> {
    want.iter().enumerate().find_map(|(k, w)| {
        let (g, w) = (got[from + k], sample(w));
        (!matches(g, w)).then(|| format!("sample {}: {g} against {w}", from + k))
    })
}

/// How `got` differs from the golden sound of `fields` (kind first), if
/// it does; None also for a hashed line off the fixtures' platform.
fn miss(got: &[f32], fields: &[&str]) -> Option<String> {
    let (kind, fields) = (fields[0], &fields[1..]);
    match kind {
        "full" if got.len() != fields.len() => {
            Some(format!("{} samples, not {}", got.len(), fields.len()))
        }
        "full" => first_miss(got, 0, fields),
        "hashed" if !BIT_EXACT => None,
        "hashed" => {
            let count: usize = fields[0].parse().expect("count");
            let (head, rest) = fields[2..].split_at(16);
            let (middle, last) = rest[1..].split_at(16);
            if got.len() != count {
                return Some(format!("{} samples, not {count}", got.len()));
            }
            first_miss(got, 0, head)
                .or_else(|| first_miss(got, rest[0].parse().expect("middle"), middle))
                .or_else(|| first_miss(got, count - 16, last))
                .or_else(|| {
                    (format!("{:016x}", fnv(got)) != fields[1]).then(|| "hash differs".into())
                })
        }
        other => panic!("unknown kind {other}"),
    }
}

#[test]
fn sounds_as_dart() {
    let (mut notes, mut runs, mut missed) = (0, 0, Vec::new());
    for line in FIXTURES
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let fields: Vec<&str> = line.split(' ').collect();
        let rate: u32 = fields[1].parse().expect("rate");
        let mut renderer = Renderer::new(rate).unwrap().with_data(chiff_organ::data());
        let (sound, rest) = match fields[0] {
            "note" => {
                notes += 1;
                let organ = Organ::default().registration(registration(fields[5]));
                let note = Note::new(
                    Instrument::Organ(organ),
                    double(fields[2]),
                    Micros(fields[3].parse().expect("micros")),
                )
                .seed(fields[4].parse().expect("seed"));
                (Sound::Note(note), &fields[6..])
            }
            "run" => {
                runs += 1;
                let touch = match fields[4] {
                    "legato" => OrganTouch::Legato,
                    "detached" => OrganTouch::Detached,
                    other => panic!("touch {other}"),
                };
                let organ = Organ::default()
                    .registration(registration(fields[3]))
                    .touch(touch);
                let steps = fields[5]
                    .split(',')
                    .map(|step| {
                        let (hz, micros) = step.split_once(':').expect("step");
                        let length = Micros(micros.parse().expect("micros"));
                        match hz {
                            "rest" => Step::rest(length),
                            hz => Step::note(double(hz), length),
                        }
                    })
                    .collect();
                let run = Run::new(Instrument::Organ(organ), steps)
                    .seed(fields[2].parse().expect("seed"));
                (Sound::Run(run), &fields[6..])
            }
            other => panic!("unknown line {other}"),
        };
        let got = renderer.render(&sound).expect("renders").samples;
        if let Some(why) = miss(&got, rest) {
            missed.push(format!("{}: {why}", fields[..6].join(" ")));
        }
    }
    assert_eq!((notes, runs), (114, 24), "lines checked");
    assert!(
        missed.is_empty(),
        "{} missed:\n{}",
        missed.len(),
        missed.join("\n")
    );
}
