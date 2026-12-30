//! Cue sounds through the machine's speakers.

use sqyre_domain::LogType;
use std::borrow::Cow;
use std::io::Cursor;

use parking_lot::Mutex;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink};
use sqyre_ports::diag::note;
use sqyre_ports::{Cue, CuePlayer};

const FINISH: &[u8] = include_bytes!("../assets/sounds/finish.mp3");
const ADD: &[u8] = include_bytes!("../assets/sounds/add.mp3");
const DELETE: &[u8] = include_bytes!("../assets/sounds/delete.mp3");

/// The speakers, open only while a cue plays. Cues that overlap share
/// one stream: a second one fails on PipeWire's Pulse socket.
#[derive(Default)]
pub struct OsCues {
    open: Mutex<Option<Open>>,
}

struct Open {
    sink: MixerDeviceSink,
    playing: usize,
}

fn built_in(cue: Cue) -> &'static [u8] {
    match cue {
        Cue::Finish => FINISH,
        Cue::Add => ADD,
        Cue::Delete => DELETE,
    }
}

/// The sound of `cue`: the user's `file`, or the built-in one when there
/// is none or it cannot be read.
fn sound(cue: Cue, file: &str) -> Decoder<Cursor<Cow<'static, [u8]>>> {
    let file = file.trim();
    if !file.is_empty() {
        match std::fs::read(file) {
            Ok(bytes) => match Decoder::new(Cursor::new(Cow::Owned(bytes))) {
                Ok(sound) => return sound,
                Err(error) => note(
                    LogType::SoundCues.failed(),
                    &format!("sound: the chosen file does not play: {error}"),
                ),
            },
            Err(error) => note(
                LogType::SoundCues.failed(),
                &format!("sound: the chosen file cannot be read: {error}"),
            ),
        }
    }
    Decoder::new(Cursor::new(Cow::Borrowed(built_in(cue)))).expect("the built-in sounds are MP3s")
}

impl OsCues {
    fn try_play(&self, cue: Cue, volume: f32, file: &str) -> Result<(), String> {
        let sound = sound(cue, file);
        let player = {
            let mut open = self.open.lock();
            let speakers = match open.as_mut() {
                Some(speakers) => speakers,
                None => open.insert(Open {
                    sink: speakers()?,
                    playing: 0,
                }),
            };
            let player = rodio::Player::connect_new(speakers.sink.mixer());
            speakers.playing += 1;
            player
        };
        player.set_volume(volume);
        player.append(sound);
        player.sleep_until_end();
        let mut open = self.open.lock();
        if let Some(speakers) = open.as_mut() {
            speakers.playing -= 1;
            if speakers.playing == 0 {
                *open = None;
            }
        }
        Ok(())
    }
}

impl CuePlayer for OsCues {
    fn play(&self, cue: Cue, volume: f32, file: &str) {
        if let Err(error) = self.try_play(cue, volume, file) {
            note(
                LogType::SoundCues.failed(),
                &format!("sound: {cue:?} not played: {error}"),
            );
        }
    }
}

/// Linux goes through PulseAudio (PipeWire's Pulse socket included):
/// ALSA loads its PipeWire plugin from the folder of the distribution
/// Sqyre was built on, and that plugin's clock fails. In Flatpak the
/// runtime's own ALSA works, and the Pulse client may lack the host's
/// cookie, so there ALSA is the second try.
#[cfg(target_os = "linux")]
fn speakers() -> Result<MixerDeviceSink, String> {
    let pulse = open_on(cpal::HostId::PulseAudio);
    if pulse.is_err() && crate::env::in_flatpak() {
        return open_on(cpal::HostId::Alsa).or(pulse);
    }
    pulse
}

#[cfg(target_os = "linux")]
fn open_on(host: cpal::HostId) -> Result<MixerDeviceSink, String> {
    use cpal::traits::HostTrait;
    let name = format!("{host:?}");
    let failed = |error: String| format!("{name}: {error}");
    let device = cpal::host_from_id(host)
        .map_err(|error| failed(error.to_string()))?
        .default_output_device()
        .ok_or_else(|| failed("no output device".into()))?;
    let sink = DeviceSinkBuilder::from_device(device).map_err(|error| failed(error.to_string()))?;
    // PipeWire's own format is often a 24-bit one the mixer lacks; the
    // server converts.
    opened(sink.with_sample_format(cpal::SampleFormat::F32)).map_err(failed)
}

#[cfg(not(target_os = "linux"))]
fn speakers() -> Result<MixerDeviceSink, String> {
    opened(DeviceSinkBuilder::from_default_device().map_err(|error| error.to_string())?)
}

fn opened(sink: DeviceSinkBuilder) -> Result<MixerDeviceSink, String> {
    let mut sink = sink.open_stream().map_err(|error| error.to_string())?;
    sink.log_on_drop(false);
    Ok(sink)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cue_has_a_sound_and_an_unusable_file_falls_back_to_it() {
        let dir = tempfile::tempdir().expect("tempdir");
        let not_a_sound = dir.path().join("notes.mp3");
        std::fs::write(&not_a_sound, "hello").expect("file");
        let missing = dir.path().join("missing.mp3");
        for cue in [Cue::Finish, Cue::Add, Cue::Delete] {
            let samples = sound(cue, "").count();
            assert!(samples > 1000, "{cue:?}: {samples}");
            for file in [&not_a_sound, &missing] {
                assert_eq!(sound(cue, &file.to_string_lossy()).count(), samples);
            }
        }
    }
}
