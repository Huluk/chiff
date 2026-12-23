//! The mix formula of [`Plan`](crate::Plan), checked against Tontreffer's
//! mixer; nothing here but [`span`] allocates.

use crate::plan::{GoesOn, Placement, TrackFade};
use crate::synth::rise;

/// What a placement reads: its clip, going on as another where it does.
struct Reading<'a> {
    clip: &'a [f32],
    then: Option<(&'a [f32], GoesOn)>,
}

impl<'a> Reading<'a> {
    fn of<C: AsRef<[f32]>>(p: &Placement, clips: &'a [C]) -> Reading<'a> {
        Reading {
            clip: clips[p.clip].as_ref(),
            then: p.goes_on.map(|on| (clips[on.clip].as_ref(), on)),
        }
    }

    fn len(&self) -> usize {
        self.then.map_or(self.clip.len(), |(then, _)| then.len())
    }

    fn at(&self, i: usize) -> f32 {
        let Some((then, on)) = self.then else {
            return self.clip[i];
        };
        let w = if i < on.from {
            0.0
        } else if i < on.from + on.over {
            rise((i - on.from) as f64 / on.over as f64)
        } else {
            1.0
        };
        let rest = if w < 1.0 {
            f64::from(self.clip[i]) * (1.0 - w)
        } else {
            0.0
        };
        (f64::from(then[i]) * w + rest) as f32
    }
}

/// The stretch of its clip a placement sounds.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Extent {
    skip: usize,
    count: usize,
}

/// The stretch of its clip, of `clips` (by [`Placement::clip`]), that `p`
/// sounds.
pub(crate) fn extent<C: AsRef<[f32]>>(p: &Placement, clips: &[C]) -> Extent {
    let read = Reading::of(p, clips);
    let skip = p.skip.find(read.len(), |i| read.at(i));
    Extent {
        skip,
        count: p.count.min(read.len().saturating_sub(skip)),
    }
}

/// Adds `p`, sounding `extent` of its clip, to `out`, the plan's samples
/// from `from` on.
pub(crate) fn add<C: AsRef<[f32]>>(
    p: &Placement,
    extent: Extent,
    clips: &[C],
    from: u64,
    out: &mut [f32],
) {
    let read = Reading::of(p, clips);
    let Extent { skip, count: n } = extent;
    let to = from + out.len() as u64;
    let last = (n as u64).min(to.saturating_sub(p.at));
    for j in from.saturating_sub(p.at)..last {
        let i = (p.at + j - from) as usize;
        let j = j as usize;
        let left = n - 1 - j;
        let fading = if left < p.fade_out {
            rise(left as f64 / p.fade_out as f64)
        } else {
            1.0
        };
        let add = f64::from(read.at(skip + j)) * p.gain * level_at(p, j) * fading;
        out[i] = (f64::from(out[i]) + add) as f32;
    }
}

/// Fades `out`, the plan's samples from `from` on, by `fade`.
pub(crate) fn fade_out(fade: TrackFade, from: u64, out: &mut [f32]) {
    let first = fade.from.saturating_sub(from);
    if first >= out.len() as u64 {
        return;
    }
    let end = fade.from + fade.over;
    for (i, sample) in (from + first..).zip(&mut out[first as usize..]) {
        let scale = if i >= end {
            0.0
        } else {
            (end - i) as f64 / fade.over as f64
        };
        *sample = (f64::from(*sample) * scale) as f32;
    }
}

/// Samples `from..to` of the mix of `placements` of `clips`, faded by
/// `fade`, by the formula of [`Plan`](crate::Plan).
#[cfg(any(test, feature = "testing"))]
pub fn span(
    placements: &[Placement],
    fade: Option<TrackFade>,
    clips: &[&[f32]],
    from: u64,
    to: u64,
) -> Vec<f32> {
    let mut out = vec![0.0f32; (to - from) as usize];
    for p in placements {
        add(p, extent(p, clips), clips, from, &mut out);
    }
    if let Some(fade) = fade {
        fade_out(fade, from, &mut out);
    }
    out
}

/// `start` going on as `then` by `on`, as long as `then`.
#[cfg(test)]
pub(crate) fn going_on(start: &[f32], then: &[f32], on: GoesOn) -> Vec<f32> {
    let read = Reading {
        clip: start,
        then: Some((then, on)),
    };
    (0..read.len()).map(|i| read.at(i)).collect()
}

/// The level of `p` at its sample `j`, its glides taken in turn.
fn level_at(p: &Placement, j: usize) -> f64 {
    let j = j as i64;
    let mut level = p.level;
    for g in &p.glides {
        if j < g.at {
            break;
        }
        level = if j >= g.at + g.over as i64 {
            g.to
        } else {
            level + (g.to - level) * rise((j - g.at) as f64 / g.over as f64)
        };
    }
    level
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{double, fields, int, sound_miss};
    use crate::plan::{Glide, Plan, Skip};

    const MIX: &str = include_str!("../../fixtures/mix.txt");

    fn f32s(fields: &[&str]) -> Vec<f32> {
        fields
            .iter()
            .map(|f| f32::from_bits(u32::from_str_radix(f, 16).unwrap()))
            .collect()
    }

    fn placement(line: &[&str]) -> Placement {
        let skip = match line[3].split(':').collect::<Vec<_>>()[..] {
            ["rising", from, within] => Skip::RisingFrom {
                from: from.parse().unwrap(),
                within: within.parse().unwrap(),
            },
            [at] => Skip::At(at.parse().unwrap()),
            _ => panic!("not a skip: {}", line[3]),
        };
        let glides = match line[8] {
            "-" => Vec::new(),
            glides => glides
                .split(',')
                .map(|g| {
                    let g: Vec<_> = g.split(':').collect();
                    Glide {
                        at: int(g[0]),
                        over: int(g[1]) as usize,
                        to: double(g[2]),
                    }
                })
                .collect(),
        };
        Placement {
            clip: int(line[1]) as usize,
            at: int(line[2]) as u64,
            skip,
            count: int(line[4]) as usize,
            fade_out: int(line[5]) as usize,
            gain: double(line[6]),
            level: double(line[7]),
            glides,
            goes_on: match line[9].split(':').collect::<Vec<_>>()[..] {
                ["-"] => None,
                [clip, from, over] => Some(GoesOn {
                    clip: clip.parse().unwrap(),
                    from: from.parse().unwrap(),
                    over: over.parse().unwrap(),
                }),
                _ => panic!("not a goes-on: {}", line[9]),
            },
            release: false,
        }
    }

    /// Each case of the fixtures mixed whole and by stretches, the
    /// stretches from [`Plan::placements_in`] alone, against Tontreffer's
    /// `NotesMixer`: bit for bit on the fixtures' platform.
    #[test]
    fn mixes_as_the_reference_mixer() {
        let mut cases = 0;
        let mut lines = fields(MIX).peekable();
        while let Some(case) = lines.next() {
            assert_eq!(case[0], "case");
            let fade = match case[3] {
                "-" => None,
                from => Some(TrackFade {
                    from: int(from) as u64,
                    over: int(case[4]) as u64,
                }),
            };
            let (mut clips, mut placements, mut spans) = (vec![], vec![], vec![]);
            while let Some(line) = lines.next_if(|line| line[0] != "case") {
                match line[0] {
                    "layer" => clips.push(f32s(&line[1..])),
                    "place" => placements.push(placement(&line)),
                    "span" => spans.push(line),
                    other => panic!("unknown line {other}"),
                }
            }
            let clips: Vec<&[f32]> = clips.iter().map(Vec::as_slice).collect();
            let plan = Plan::new(48_000, vec![], placements.clone(), fade);
            for line in spans {
                let (from, to) = (int(line[1]) as u64, int(line[2]) as u64);
                let whole = span(&placements, fade, &clips, from, to);
                let stretch = span(plan.placements_in(from..to), fade, &clips, from, to);
                for got in [whole, stretch] {
                    let miss = sound_miss(&got, "full", &line[3..]);
                    assert_eq!(miss, None, "{} {from}..{to}", case[1]);
                }
            }
            cases += 1;
        }
        assert_eq!(cases, 7);
    }
}
