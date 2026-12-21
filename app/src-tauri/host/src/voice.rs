//! Talking instead of typing: the microphone is recorded here (Windows), the
//! words are written down by Whisper inside WSL (`whisper-server`, on the
//! graphics card), and only the text goes to the page.
//!
//! Whisper is started when you first talk and stopped after [`IDLE`] without
//! use. It listens on 127.0.0.1 inside WSL under a path nobody can guess, and
//! it ends when this program does: it waits on our pipe and quits when that
//! closes. Sound goes to it through `curl` in WSL, on stdin.

use anyhow::{Context, Result, anyhow, bail};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What Whisper wants.
pub const RATE: u32 = 16_000;
/// Whisper is stopped after this long without use (it holds about 0.5 GB of graphics memory).
pub const IDLE: Duration = Duration::from_secs(5 * 60);
/// The longest it listens in one go.
pub const LONGEST: Duration = Duration::from_secs(120);
/// Less speech than this is taken as a slip, not as something said.
const SPEECH: f32 = 0.3;

/// The model: `MARIGOLD_WHISPER_MODEL`, else the small English one in `~/.local/share/whisper` (or whichever is there, see [`START`]).
pub fn model() -> String {
    std::env::var("MARIGOLD_WHISPER_MODEL").unwrap_or_else(|_| format!("{}/.local/share/whisper/ggml-small.en-q5_1.bin", clawd::paths::linux_home()))
}

// ---------------------------------------------------------------------------
// Sound
// ---------------------------------------------------------------------------

/// Interleaved samples at any rate and channel count, as one channel at [`RATE`].
pub fn to_whisper(samples: &[f32], channels: u16, rate: u32) -> Vec<f32> {
    let channels = channels.max(1) as usize;
    let mono: Vec<f32> = samples.chunks(channels).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect();
    if rate == RATE || rate == 0 {
        return mono;
    }
    // Each output sample is the average of the input around it: enough of a
    // low-pass for speech, and nothing above 8 kHz folds back.
    let step = rate as f64 / RATE as f64;
    let n = (mono.len() as f64 / step) as usize;
    let half = (step / 2.0).max(0.5);
    (0..n)
        .map(|i| {
            let t = i as f64 * step;
            let a = ((t - half).ceil().max(0.0)) as usize;
            let b = (((t + half).floor()) as usize).min(mono.len() - 1);
            let s = &mono[a.min(b)..=b];
            s.iter().sum::<f32>() / s.len() as f32
        })
        .collect()
}

/// Louder when it was quiet (at most 10 times), so a soft voice reads as well as a loud one.
pub fn level(samples: &mut [f32]) {
    let peak = samples.iter().fold(0f32, |m, s| m.max(s.abs()));
    if peak > 0.0 {
        let gain = (0.9 / peak).min(10.0);
        if gain > 1.0 {
            samples.iter_mut().for_each(|s| *s *= gain);
        }
    }
}

/// How loud, from 0 to 1, for the meter (root mean square, on a scale a voice fills).
pub fn loudness(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
    // -60 dB is nothing, -12 dB is a raised voice.
    ((20.0 * rms.max(1e-6).log10() + 60.0) / 48.0).clamp(0.0, 1.0)
}

/// Seconds of speech in a clip at [`RATE`]: 20 ms pieces clearly louder than its quietest ones.
/// Whisper writes words even for silence ("you", "Thank you."), so a clip without
/// enough of it is not sent.
pub fn speech_seconds(samples: &[f32]) -> f32 {
    let frame = (RATE / 50) as usize;
    let mut rms: Vec<f32> = samples.chunks(frame).filter(|c| c.len() == frame).map(|c| (c.iter().map(|s| s * s).sum::<f32>() / frame as f32).sqrt()).collect();
    if rms.is_empty() {
        return 0.0;
    }
    let loud = {
        let mut sorted = rms.clone();
        sorted.sort_by(f32::total_cmp);
        let floor = sorted[sorted.len() / 5];
        // A clip that is speech all through has no quiet part to compare with.
        (floor * 3.0).clamp(0.004, 0.02)
    };
    rms.retain(|r| *r > loud);
    rms.len() as f32 / 50.0
}

/// Enough was said to write down.
pub fn said_something(samples: &[f32]) -> bool {
    speech_seconds(samples) >= SPEECH
}

/// A WAV file (16-bit, one channel, [`RATE`]).
pub fn wav(samples: &[f32]) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + data as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&1u16.to_le_bytes()); // one channel
    w.extend_from_slice(&RATE.to_le_bytes());
    w.extend_from_slice(&(RATE * 2).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        w.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    w
}

/// The samples of a 16-bit PCM WAV file, with its channels and rate (for tests and `--voice-smoke`).
pub fn read_wav(bytes: &[u8]) -> Result<(Vec<f32>, u16, u32)> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        bail!("not a WAV file");
    }
    let (mut at, mut format) = (12, None);
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let len = u32::from_le_bytes(bytes[at + 4..at + 8].try_into()?) as usize;
        let body = bytes.get(at + 8..(at + 8 + len).min(bytes.len())).context("cut-off WAV")?;
        if id == b"fmt " && body.len() >= 16 {
            let bits = u16::from_le_bytes([body[14], body[15]]);
            if u16::from_le_bytes([body[0], body[1]]) != 1 || bits != 16 {
                bail!("only 16-bit PCM WAV");
            }
            format = Some((u16::from_le_bytes([body[2], body[3]]), u32::from_le_bytes(body[4..8].try_into()?)));
        } else if id == b"data" {
            let (channels, rate) = format.context("WAV without a format")?;
            let samples = body.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
            return Ok((samples, channels, rate));
        }
        at += 8 + len + (len & 1);
    }
    bail!("WAV without sound")
}

/// What Whisper wrote, without what it adds for no words: `[BLANK_AUDIO]`, `(music)`.
pub fn clean(text: &str) -> String {
    let (mut out, mut depth, mut star) = (String::new(), 0i32, false);
    for c in text.chars() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = (depth - 1).max(0),
            '*' => star = !star,
            _ if depth == 0 && !star => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---------------------------------------------------------------------------
// Whisper, kept loaded while it is used
// ---------------------------------------------------------------------------

struct Server {
    child: Child,
    /// Whisper quits when this closes.
    hold: Option<ChildStdin>,
    port: u16,
    path: String,
}

impl Drop for Server {
    fn drop(&mut self) {
        // Closing our end ends it, and then the shell; wsl.exe goes with them.
        drop(self.hold.take());
        let until = Instant::now() + Duration::from_secs(3);
        while self.child.try_wait().ok().flatten().is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn random() -> u64 {
    let mut h = RandomState::new().build_hasher();
    h.write_u128(Instant::now().elapsed().as_nanos() ^ std::process::id() as u128);
    h.finish()
}

/// Runs `whisper-server`, says `ready` once it answers, then waits for its input to close.
const START: &str = r#"
m=$1 port=$2 path=$3
# Kept as 3, because the sh of Debian and Ubuntu gives what runs in the background an empty input.
exec 3<&0
# What Windows starts here has a short PATH: the guide puts Whisper in ~/.local/bin.
PATH=$PATH:$HOME/.local/bin:$HOME/.cargo/bin:/usr/local/bin
command -v whisper-server >/dev/null || { echo "Talking needs whisper-server, and it is not installed. The guide says how, under Talk."; exit 1; }
# Another model in that folder is as good: whoever speaks another language has one without ".en".
[ -f "$m" ] || for f in "${m%/*}"/ggml-*.bin; do [ -f "$f" ] && m=$f; done
case ${m##*/} in *.en*) l=en ;; *) l=auto ;; esac
[ -f "$m" ] || { echo "Talking needs the Whisper model $m, and it is not there. The guide says how, under Talk."; exit 1; }
whisper-server -m "$m" --host 127.0.0.1 --port "$port" --request-path "/$path" -l $l -nt -sns >/dev/null 2>&1 3<&- &
p=$!
# This ends Whisper when our pipe closes, even when this shell is killed first.
( cat <&3 >/dev/null; kill $p 2>/dev/null ) &
until curl -s -o /dev/null "http://127.0.0.1:$port/$path/"; do kill -0 $p 2>/dev/null || { echo "whisper-server ended"; exit 1; }; sleep 0.1; done
echo ready
wait $p
"#;

/// Whisper, started on first use and stopped after [`IDLE`]. `warm`: it is running, readable while
/// it starts (that holds the lock for seconds).
#[derive(Clone, Default)]
pub struct Whisper(Arc<Mutex<(Option<Server>, Option<Instant>)>>, Arc<std::sync::atomic::AtomicBool>);

impl Whisper {
    /// Start it unless it runs. Blocks until it is ready (seconds the first time).
    pub fn ready(&self) -> Result<()> {
        let mut s = self.0.lock().unwrap();
        s.1 = Some(Instant::now());
        if let Some(server) = &mut s.0 {
            if server.child.try_wait().ok().flatten().is_none() {
                return Ok(());
            }
            s.0 = None;
            self.1.store(false, std::sync::atomic::Ordering::Relaxed);
        }
        let mut last = anyhow!("Whisper did not start");
        for _ in 0..3 {
            let port = 20_000 + (random() % 20_000) as u16;
            let path = format!("{:016x}", random());
            match start(port, &path) {
                Ok(server) => {
                    s.0 = Some(server);
                    self.1.store(true, std::sync::atomic::Ordering::Relaxed);
                    return Ok(());
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// Write down a WAV file. Starts Whisper when it is not running.
    pub fn transcribe(&self, wav: &[u8]) -> Result<String> {
        self.ready()?;
        let (port, path) = {
            let s = self.0.lock().unwrap();
            let server = s.0.as_ref().context("Whisper stopped")?;
            (server.port, server.path.clone())
        };
        let text = post(port, &path, wav)?;
        self.0.lock().unwrap().1 = Some(Instant::now());
        Ok(text)
    }

    /// Running and ready; false while it starts. Never waits.
    pub fn running(&self) -> bool {
        self.1.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Stop it when it was not used for `idle`. Call now and then.
    pub fn stop_if_idle(&self, idle: Duration) {
        let mut s = self.0.lock().unwrap();
        if s.0.is_some() && s.1.is_some_and(|t| t.elapsed() >= idle) {
            s.0 = None;
            self.1.store(false, std::sync::atomic::Ordering::Relaxed);
        }
    }

    pub fn stop(&self) {
        self.0.lock().unwrap().0 = None;
        self.1.store(false, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Send a WAV file to Whisper through `curl` in WSL, and take its words.
fn post(port: u16, path: &str, wav: &[u8]) -> Result<String> {
    let url = format!("http://127.0.0.1:{port}/{path}/inference");
    let mut c = clawd::paths::linux_command("curl");
    c.args(["-sS", "--fail-with-body", "--max-time", "120", "-F", "file=@-", "-F", "response_format=text", &url]);
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().context("could not start curl in WSL")?;
    let mut stdin = child.stdin.take().unwrap();
    let body = wav.to_vec();
    let writer = std::thread::spawn(move || stdin.write_all(&body));
    let out = child.wait_with_output()?;
    let _ = writer.join();
    if !out.status.success() {
        bail!("Whisper did not answer: {}{}", String::from_utf8_lossy(&out.stderr).trim(), String::from_utf8_lossy(&out.stdout).trim());
    }
    Ok(clean(&String::from_utf8_lossy(&out.stdout)))
}

fn start(port: u16, path: &str) -> Result<Server> {
    let mut c = clawd::paths::linux_command("sh");
    c.args(["-c", START, "sh", &model(), &port.to_string(), path]);
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().context("could not start WSL")?;
    let hold = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(stdout).read_line(&mut line);
        let _ = tx.send(line);
    });
    let server = Server { child, hold: Some(hold), port, path: path.into() };
    match rx.recv_timeout(Duration::from_secs(60)) {
        Ok(line) if line.trim() == "ready" => {
            // The first time on the graphics card takes seconds: spend them on a second of silence.
            post(port, path, &wav(&vec![0.0; RATE as usize]))?;
            Ok(server)
        }
        Ok(line) if !line.trim().is_empty() => Err(anyhow!("{}", line.trim())),
        _ => Err(anyhow!("Whisper did not start within a minute")), // dropping it stops it
    }
}

// ---------------------------------------------------------------------------
// The microphone
// ---------------------------------------------------------------------------

/// What was recorded, as it came from the device.
pub struct Clip {
    pub samples: Vec<f32>,
    pub channels: u16,
    pub rate: u32,
    pub device: String,
}

/// The microphone while it records. Its own thread owns the device stream
/// (it may not move between threads); dropping this ends it.
pub struct Recording {
    stop: std::sync::mpsc::Sender<()>,
    done: std::sync::mpsc::Receiver<Result<Clip>>,
}

impl Recording {
    /// Start recording from Windows' default microphone (`MARIGOLD_VOICE_DEVICE`: one whose name contains that).
    /// `meter` gets the loudness about 15 times a second.
    pub fn start(meter: impl Fn(f32) + Send + 'static) -> Result<Recording> {
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let (done_tx, done) = std::sync::mpsc::channel();
        let (opened_tx, opened) = std::sync::mpsc::channel::<Result<()>>();
        std::thread::Builder::new().name("microphone".into()).spawn(move || {
            let r = record(stopped, meter, |r| drop(opened_tx.send(r)));
            let _ = done_tx.send(r);
        })?;
        opened.recv().map_err(|_| anyhow!("the microphone did not open"))??;
        Ok(Recording { stop, done })
    }

    /// Stop and take what was recorded.
    pub fn finish(self) -> Result<Clip> {
        let _ = self.stop.send(());
        self.done.recv_timeout(Duration::from_secs(5)).map_err(|_| anyhow!("the microphone did not stop"))?
    }
}

#[cfg(windows)]
fn record(stopped: std::sync::mpsc::Receiver<()>, meter: impl Fn(f32) + Send + 'static, opened: impl FnOnce(Result<()>)) -> Result<Clip> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let setup = || -> Result<(cpal::Stream, Arc<Mutex<Vec<f32>>>, u16, u32, String)> {
        let host = cpal::default_host();
        let device = match std::env::var("MARIGOLD_VOICE_DEVICE") {
            Ok(want) => host.input_devices()?.find(|d| d.name().is_ok_and(|n| n.contains(&want))).with_context(|| format!("no microphone called {want}"))?,
            Err(_) => host.default_input_device().context("Windows has no microphone set (Settings > System > Sound > Input)")?,
        };
        let name = device.name().unwrap_or_else(|_| "the microphone".into());
        let config = device.default_input_config().with_context(|| format!("{name} can't be opened"))?;
        let (channels, rate) = (config.channels(), config.sample_rate().0);
        let samples = Arc::new(Mutex::new(Vec::<f32>::with_capacity(rate as usize * channels as usize * 10)));
        let most = LONGEST.as_secs() as usize * rate as usize * channels as usize;
        let (sink, mut since, mut chunk) = (samples.clone(), Instant::now(), Vec::<f32>::new());
        let mut take = move |data: &[f32]| {
            let mut s = sink.lock().unwrap();
            let room = most.saturating_sub(s.len());
            s.extend_from_slice(&data[..data.len().min(room)]);
            drop(s);
            chunk.extend_from_slice(data);
            if since.elapsed() >= Duration::from_millis(66) {
                meter(loudness(&chunk));
                chunk.clear();
                since = Instant::now();
            }
        };
        let err = |e| eprintln!("microphone: {e}");
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_input_stream(&config.into(), move |d: &[f32], _: &_| take(d), err, None),
            cpal::SampleFormat::I16 => device.build_input_stream(&config.into(), move |d: &[i16], _: &_| take(&d.iter().map(|s| *s as f32 / 32768.0).collect::<Vec<_>>()), err, None),
            cpal::SampleFormat::I32 => device.build_input_stream(&config.into(), move |d: &[i32], _: &_| take(&d.iter().map(|s| *s as f32 / 2_147_483_648.0).collect::<Vec<_>>()), err, None),
            f => bail!("{name} sends sound as {f:?}, which this can't read"),
        }
        .with_context(|| format!("{name} can't be opened"))?;
        stream.play().with_context(|| format!("{name} did not start"))?;
        Ok((stream, samples, channels, rate, name))
    };
    let (stream, samples, channels, rate, device) = match setup() {
        Ok(s) => {
            opened(Ok(()));
            s
        }
        Err(e) => {
            let msg = format!("{e:#}");
            opened(Err(e));
            bail!(msg)
        }
    };
    let _ = stopped.recv_timeout(LONGEST + Duration::from_secs(1));
    drop(stream);
    let samples = std::mem::take(&mut *samples.lock().unwrap());
    Ok(Clip { samples, channels, rate, device })
}

#[cfg(not(windows))]
fn record(_: std::sync::mpsc::Receiver<()>, _: impl Fn(f32) + Send + 'static, opened: impl FnOnce(Result<()>)) -> Result<Clip> {
    opened(Err(anyhow!("talking works in the Windows app only")));
    bail!("talking works in the Windows app only")
}

/// A clip as Whisper gets it, or why it is not worth sending.
pub fn prepare(clip: &Clip) -> std::result::Result<Vec<u8>, String> {
    let mut s = to_whisper(&clip.samples, clip.channels, clip.rate);
    if !said_something(&s) {
        return Err(if clip.samples.iter().all(|s| *s == 0.0) {
            format!("No sound came from {}. Is it muted, or is another microphone the one Windows uses?", clip.device)
        } else {
            "Nothing was heard. Hold the key while you talk.".into()
        });
    }
    level(&mut s);
    Ok(wav(&s))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, secs: f32, amp: f32) -> Vec<f32> {
        (0..(rate as f32 * secs) as usize).map(|i| amp * (i as f32 * 220.0 * std::f32::consts::TAU / rate as f32).sin()).collect()
    }

    #[test]
    fn resampling_keeps_length_and_level() {
        let s = tone(48_000, 1.0, 0.5);
        let out = to_whisper(&s, 1, 48_000);
        assert_eq!(out.len(), 16_000);
        let peak = out.iter().fold(0f32, |m, x| m.max(x.abs()));
        assert!((0.45..=0.51).contains(&peak), "{peak}");
        assert_eq!(to_whisper(&tone(44_100, 2.0, 0.5), 1, 44_100).len(), 32_000);
    }

    #[test]
    fn channels_are_averaged() {
        let stereo: Vec<f32> = (0..100).flat_map(|_| [0.2, 0.4]).collect();
        let out = to_whisper(&stereo, 2, RATE);
        assert_eq!(out.len(), 100);
        assert!(out.iter().all(|s| (s - 0.3).abs() < 1e-6));
        let four: Vec<f32> = (0..30).flat_map(|_| [0.1, 0.1, 0.1, 0.5]).collect();
        assert!((to_whisper(&four, 4, RATE)[0] - 0.2).abs() < 1e-6);
    }

    #[test]
    fn silence_and_steady_noise_are_not_speech() {
        assert!(!said_something(&vec![0.0; 48_000]));
        // Steady hiss, as loud everywhere: nothing stands out of it.
        let hiss: Vec<f32> = (0..48_000).map(|i| 0.01 * ((i * 7919 % 1000) as f32 / 500.0 - 1.0)).collect();
        assert!(!said_something(&hiss));
        // A click is not a sentence.
        let mut click = vec![0.0; 48_000];
        click[1000..1200].fill(0.5);
        assert!(!said_something(&click));
    }

    #[test]
    fn a_voice_is_speech() {
        let mut s = vec![0.0f32; 8_000];
        s.extend(tone(RATE, 1.0, 0.1));
        s.extend(vec![0.0; 8_000]);
        assert!(said_something(&s));
        assert!((speech_seconds(&s) - 1.0).abs() < 0.05);
        // A quiet one too, over a quiet room.
        let room: Vec<f32> = (0..16_000).map(|i| 0.0005 * ((i * 31 % 17) as f32 / 8.5 - 1.0)).collect();
        let mut quiet = room.clone();
        quiet.extend(tone(RATE, 0.8, 0.02));
        quiet.extend(room);
        assert!(said_something(&quiet));
    }

    #[test]
    fn quiet_is_made_louder_within_reason() {
        let mut s = tone(RATE, 0.1, 0.1);
        level(&mut s);
        assert!((s.iter().fold(0f32, |m, x| m.max(x.abs())) - 0.9).abs() < 0.01);
        let mut faint = tone(RATE, 0.1, 0.001);
        level(&mut faint);
        assert!(faint.iter().fold(0f32, |m, x| m.max(x.abs())) <= 0.0101);
        let mut loud = tone(RATE, 0.1, 0.95);
        level(&mut loud);
        assert!(loud.iter().fold(0f32, |m, x| m.max(x.abs())) > 0.94);
    }

    #[test]
    fn wav_round_trip() {
        let s = tone(RATE, 0.5, 0.5);
        let (back, channels, rate) = read_wav(&wav(&s)).unwrap();
        assert_eq!((channels, rate, back.len()), (1, RATE, s.len()));
        assert!(back.iter().zip(&s).all(|(a, b)| (a - b).abs() < 1e-3));
        assert!(read_wav(b"nonsense").is_err());
    }

    #[test]
    fn whispers_extras_are_dropped() {
        assert_eq!(clean(" Run the tests again.\n"), "Run the tests again.");
        assert_eq!(clean("[BLANK_AUDIO]"), "");
        assert_eq!(clean(" (music) Hello [laughs] there *sigh* \n"), "Hello there");
        assert_eq!(clean("open solver.rs\n then push"), "open solver.rs then push");
    }

    #[test]
    fn meter_scale() {
        assert_eq!(loudness(&[]), 0.0);
        assert_eq!(loudness(&[0.0; 100]), 0.0);
        assert!(loudness(&tone(RATE, 0.1, 0.3)) > 0.7);
    }

    #[test]
    fn an_empty_clip_names_the_device() {
        let clip = Clip { samples: vec![0.0; 96_000], channels: 2, rate: 48_000, device: "Microphone Array".into() };
        assert!(prepare(&clip).unwrap_err().contains("Microphone Array"));
        let spoke = Clip { samples: tone(48_000, 1.0, 0.2), channels: 1, rate: 48_000, device: "x".into() };
        assert!(prepare(&spoke).is_ok());
    }

    /// Needs whisper-server and the model; uses the graphics card for a few seconds.
    /// `MARIGOLD_VOICE_WAV=/path/to/speech.wav cargo test -- --ignored whisper_writes_it_down`
    #[test]
    #[ignore]
    fn whisper_writes_it_down() {
        let file = std::env::var("MARIGOLD_VOICE_WAV").expect("MARIGOLD_VOICE_WAV");
        let (samples, channels, rate) = read_wav(&std::fs::read(file).unwrap()).unwrap();
        let clip = Clip { samples, channels, rate, device: "file".into() };
        let w = Whisper::default();
        let starting = w.clone();
        let t = std::thread::spawn(move || starting.ready());
        std::thread::sleep(Duration::from_millis(300));
        assert!(!w.running(), "not running while it starts, and the question did not wait");
        t.join().unwrap().unwrap();
        let text = w.transcribe(&prepare(&clip).unwrap()).unwrap();
        assert!(text.to_lowercase().contains("tests"), "{text}");
        assert!(w.running());
        w.stop_if_idle(Duration::ZERO);
        assert!(!w.running());
    }
}
