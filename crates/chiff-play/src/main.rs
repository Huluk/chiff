//! Plays one of chiff's instruments from a MIDI keyboard. See README.md.

use std::error::Error;
use std::io::stdin;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, sync_channel};
use std::thread;
use std::time::Duration;

use chiff::{
    Cello, CelloTechnique, Clarinet, Flute, Guitar, GuitarKind, Harp, HarpKind, Harpsichord, Instrument, Live, LiveEvent,
    LivePlayer, Organ, Piano, PianoKind, PlainTone, Session,
};
use chiff_midi::LiveInput;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, FromSample, SampleFormat, SizedSample, StreamConfig, SupportedBufferSize};
use midir::{MidiInput, MidiInputPort};

type Res<T> = Result<T, Box<dyn Error>>;

const USAGE: &str = "usage: chiff-play [INSTRUMENT [KEYBOARD]]
INSTRUMENT: piano, upright, harp, folk_harp, harpsichord, guitar, classical,
pizzicato, flute, clarinet, organ, plain
KEYBOARD: part of its name, as listed";

/// Room for eight notes at once under the peak limit.
const NOTE_DB: f64 = -9.0;

/// Frames asked of the audio device at a time, where it lets one choose.
const FRAMES: u32 = 256;

/// Threads that render.
const WORKERS: usize = 2;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Res<()> {
    let mut args = std::env::args().skip(1);
    let name = args.next().unwrap_or_else(|| "piano".into());
    let instrument = instrument(&name).ok_or(USAGE)?;

    let keyboards = MidiInput::new("chiff").map_err(|error| format!("MIDI input: {error}"))?;
    let port = keyboard(&keyboards, args.next().as_deref())?;
    let keyboard = keyboards.port_name(&port)?;

    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no audio output")?;
    let supported = device.default_output_config()?;
    let mut config = supported.config();
    if let SupportedBufferSize::Range { min, max } = supported.buffer_size() {
        config.buffer_size = BufferSize::Fixed(FRAMES.clamp(*min, *max));
    }

    let session = Session::new(config.sample_rate)?.with_data(chiff_organ::data());
    let (live, player) = Live::new(&session, &instrument)?;
    let playing = AtomicBool::new(true);
    thread::scope(|scope| {
        for _ in 0..WORKERS {
            scope.spawn(|| {
                while playing.load(Ordering::Relaxed) {
                    match live.render_next() {
                        Ok(true) => {}
                        Ok(false) => thread::sleep(Duration::from_millis(1)),
                        Err(error) => eprintln!("{error}"),
                    }
                }
            });
        }
        let played = || -> Res<()> {
            let (keys, struck) = sync_channel(1024);
            let stream = open(&device, config, supported.sample_format(), player, struck)?;
            stream.play()?;
            let mut input = LiveInput::new(&instrument).gain_db(NOTE_DB);
            let _keyboard = keyboards
                .connect(
                    &port,
                    "chiff",
                    move |_, bytes, ()| {
                        // Full only where the audio has stopped.
                        input.read(bytes, |event| {
                            let _ = keys.try_send(event);
                        });
                    },
                    (),
                )
                .map_err(|error| error.to_string())?;
            println!("{name} on {keyboard}. Enter stops.");
            stdin().read_line(&mut String::new())?;
            Ok(())
        }();
        playing.store(false, Ordering::Relaxed);
        played
    })
}

fn instrument(name: &str) -> Option<Instrument> {
    Some(match name {
        "piano" => Instrument::Piano(Piano::default()),
        "upright" => Instrument::Piano(Piano::default().kind(PianoKind::Upright)),
        "harp" => Instrument::Harp(Harp::default()),
        "folk_harp" => Instrument::Harp(Harp::default().kind(HarpKind::Folk)),
        "harpsichord" => Instrument::Harpsichord(Harpsichord::default()),
        "guitar" => Instrument::Guitar(Guitar::default()),
        "classical" => Instrument::Guitar(Guitar::default().kind(GuitarKind::Classical)),
        "pizzicato" => Instrument::Cello(Cello::default().technique(CelloTechnique::Pizzicato)),
        "flute" => Instrument::Flute(Flute::default()),
        "clarinet" => Instrument::Clarinet(Clarinet::default()),
        "organ" => Instrument::Organ(Organ::default()),
        "plain" => Instrument::PlainTone(PlainTone::default()),
        _ => return None,
    })
}

/// The keyboard with `wanted` in its name, or else the first one.
fn keyboard(input: &MidiInput, wanted: Option<&str>) -> Res<MidiInputPort> {
    let ports = input.ports();
    let names: Vec<String> = ports
        .iter()
        .map(|port| input.port_name(port).unwrap_or_default())
        .collect();
    let found = match wanted {
        Some(wanted) => names.iter().position(|name| name.contains(wanted)),
        // The system's own loop, which plays nothing by itself.
        None => names.iter().position(|name| !name.contains("Midi Through")),
    };
    match found {
        Some(at) => Ok(ports[at].clone()),
        None if names.is_empty() => Err("no MIDI keyboard connected".into()),
        None => Err(format!("no such keyboard; there are: {}", names.join(", ")).into()),
    }
}

fn open(
    device: &cpal::Device,
    config: StreamConfig,
    format: SampleFormat,
    player: LivePlayer,
    keys: Receiver<LiveEvent>,
) -> Res<cpal::Stream> {
    match format {
        SampleFormat::F32 => stream::<f32>(device, config, player, keys),
        SampleFormat::I32 => stream::<i32>(device, config, player, keys),
        SampleFormat::I16 => stream::<i16>(device, config, player, keys),
        SampleFormat::U16 => stream::<u16>(device, config, player, keys),
        other => Err(format!("audio output of {other} samples").into()),
    }
}

fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    mut player: LivePlayer,
    keys: Receiver<LiveEvent>,
) -> Res<cpal::Stream> {
    let channels = usize::from(config.channels);
    // Whole blocks, so that the player knows how long they are.
    let mut mono = vec![0.0; 8192];
    let stream = device.build_output_stream(
        config,
        move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
            while let Ok(event) = keys.try_recv() {
                player.play(event);
            }
            for frames in out.chunks_mut(mono.len() * channels) {
                let mono = &mut mono[..frames.len() / channels];
                player.fill(mono);
                for (frame, sample) in frames.chunks_exact_mut(channels).zip(mono) {
                    frame.fill(T::from_sample(*sample));
                }
            }
        },
        |error| eprintln!("audio: {error}"),
        None,
    )?;
    Ok(stream)
}
