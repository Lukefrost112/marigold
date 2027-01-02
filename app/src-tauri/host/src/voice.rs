//! Talking instead of typing: the microphone is recorded here (Windows), the
//! words are written down by Whisper inside WSL (`whisper-server`, on the
//! graphics card), and only the text goes to the page.
//!
//! Whisper is started when you first talk and stopped after [`IDLE`] without
//! use. It listens on 127.0.0.1 inside WSL under a path nobody can guess, and
//! it ends when this program does: it waits on our pipe and quits when that
//! closes. Sound goes to it through `curl` in WSL, on stdin.
//!
//! What is said is written down while it is said ([`Script`]): in pieces cut at
//! pauses, so there is no length at which it stops, and the words can be read
//! (and corrected aloud) at once.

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
/// The longest it listens in one go: only for a microphone somebody forgot.
pub const LONGEST: Duration = Duration::from_secs(30 * 60);
/// While somebody talks, the words are written down again after this much more of it.
pub const FRESH: Duration = Duration::from_millis(1200);
/// How long Linux may take to answer at all, before Whisper is even looked for.
const ANSWER: Duration = Duration::from_secs(15);
/// Less speech than this is taken as a slip, not as something said.
const SPEECH: f32 = 0.3;

/// The model: `MARIGOLD_WHISPER_MODEL`, else the large quick one in `~/.local/share/whisper` (or whichever is there, see [`START`]).
pub fn model() -> String {
    std::env::var("MARIGOLD_WHISPER_MODEL").unwrap_or_else(|_| format!("{}/.local/share/whisper/ggml-large-v3-turbo-q5_0.bin", marigold_core::paths::linux_home()))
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

/// 20 ms, the piece in which loud and quiet are told apart.
const FRAME: usize = (RATE / 50) as usize;

/// How loud each whole [`FRAME`] is, and above what it counts as speech: clearly louder than the quietest ones.
fn frames(samples: &[f32]) -> (Vec<f32>, f32) {
    let rms: Vec<f32> = samples.chunks_exact(FRAME).map(|c| (c.iter().map(|s| s * s).sum::<f32>() / FRAME as f32).sqrt()).collect();
    let mut sorted = rms.clone();
    sorted.sort_by(f32::total_cmp);
    let floor = sorted.get(sorted.len() / 5).copied().unwrap_or(0.0);
    // A clip that is speech all through has no quiet part to compare with.
    (rms, (floor * 3.0).clamp(0.004, 0.02))
}

/// Seconds of speech in a clip at [`RATE`]. Whisper writes words even for silence
/// ("you", "Thank you."), so a clip without enough of it is not sent.
pub fn speech_seconds(samples: &[f32]) -> f32 {
    let (rms, loud) = frames(samples);
    rms.iter().filter(|r| **r > loud).count() as f32 / 50.0
}

/// Where to end a piece that has grown long: in the middle of its longest pause, which is
/// mostly the end of a sentence. `None`: it is short enough, or nobody has paused yet.
/// Whisper reads 30 seconds at a time, so a piece never gets longer than that.
fn cut(samples: &[f32]) -> Option<usize> {
    const SECOND: usize = 50;
    let (rms, loud) = frames(samples);
    if rms.len() < 20 * SECOND {
        return None;
    }
    let (from, to) = (6 * SECOND, (rms.len() - SECOND / 2).min(28 * SECOND));
    let (mut best, mut start) = ((0, 0), from);
    for i in from..=to {
        if i == to || rms[i] > loud {
            if i - start > best.0 {
                best = (i - start, start);
            }
            start = i + 1;
        }
    }
    if best.0 >= SECOND * 3 / 10 {
        return Some((best.1 + best.0 / 2) * FRAME);
    }
    if rms.len() < 27 * SECOND {
        return None; // a pause may still come
    }
    // No breath in 27 seconds: at the quietest tenth of a second.
    let quiet = (2 * from..to - 5).min_by(|a, b| rms[*a..a + 5].iter().sum::<f32>().total_cmp(&rms[*b..b + 5].iter().sum::<f32>()))?;
    Some((quiet + 2) * FRAME)
}

/// What is being said, as text, while it is said. The last piece is written down again and
/// again as it grows; an earlier one is finished and stays as it was read.
#[derive(Default)]
pub struct Script {
    /// Sound at [`RATE`] that isn't finished yet.
    tail: Vec<f32>,
    done: String,
    /// Something other than plain zeros came from the microphone.
    pub sound: bool,
}

impl Script {
    pub fn add(&mut self, sound: Vec<f32>) {
        self.sound |= sound.iter().any(|s| *s != 0.0);
        self.tail.extend(sound);
    }

    /// Everything said so far. `write` turns one piece of sound into words; it also gets the words before it.
    pub fn write(&mut self, mut write: impl FnMut(&[f32], &str) -> Result<String>) -> Result<String> {
        while let Some(at) = cut(&self.tail) {
            if said_something(&self.tail[..at]) {
                self.done = join(&self.done, &write(&self.tail[..at], &self.done)?);
            }
            self.tail.drain(..at); // only now: after an error it is tried again
        }
        if !said_something(&self.tail) {
            return Ok(self.done.clone());
        }
        Ok(join(&self.done, &write(&self.tail, &self.done)?))
    }
}

/// Two pieces of text with one space between them.
fn join(a: &str, b: &str) -> String {
    [a.trim_end(), b.trim()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" ")
}

/// What Whisper reads before it listens: words it wouldn't expect, spelled right, and the text so far.
/// The hesitations tell it to keep yours. It takes about 200 words and forgets the start of a longer one.
pub fn hint(words: &str, before: &str) -> String {
    let safe = |s: &str| s.chars().map(|c| if c.is_alphanumeric() || " .,?!'-".contains(c) { c } else { ' ' }).collect::<String>();
    let (words, before) = (safe(words), safe(before));
    let skip = before.chars().count().saturating_sub(300);
    let last: String = before.chars().skip(skip).collect();
    // Not from the middle of a word.
    let last = if skip == 0 { last.as_str() } else { last.split_once(' ').map_or("", |(_, rest)| rest) };
    let words: String = words.chars().take(500).collect();
    join(&format!("Um, so, okay, wait, no. {}", words.trim()), last)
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

/// Says `here` at once, runs `whisper-server`, says `ready` once it answers, then waits for its input to close.
const START: &str = r#"
echo here
m=$1 port=$2 path=$3
# Kept as 3, because the sh of Debian and Ubuntu gives what runs in the background an empty input.
exec 3<&0
# What Windows starts here has a short PATH: the guide puts Whisper in ~/.local/bin.
PATH=$PATH:$HOME/.local/bin:$HOME/.cargo/bin:/usr/local/bin
command -v whisper-server >/dev/null || { echo "Talking needs whisper-server, and it is not installed. The guide says how, under Talk."; exit 1; }
# Any other model in that folder will do.
[ -f "$m" ] || for f in "${m%/*}"/ggml-*.bin; do [ -f "$f" ] && m=$f; done
case ${m##*/} in *.en*) l=en ;; *) l=auto ;; esac
[ -f "$m" ] || { echo "Talking needs the Whisper model $m, and it is not there. The guide says how, under Talk."; exit 1; }
# Not with -nt: without its timestamps and with a hint it skips to the last sentence now and then.
whisper-server -m "$m" --host 127.0.0.1 --port "$port" --request-path "/$path" -l $l -sns >/dev/null 2>&1 3<&- &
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
            if last.is::<Silent>() {
                break; // asking again takes as long and changes nothing
            }
        }
        Err(last)
    }

    /// Write down sound at [`RATE`]. Starts Whisper when it is not running.
    pub fn transcribe(&self, sound: &[f32], hint: &str, language: &str) -> Result<String> {
        self.ready()?;
        let (port, path) = {
            let s = self.0.lock().unwrap();
            let server = s.0.as_ref().context("Whisper stopped")?;
            (server.port, server.path.clone())
        };
        let mut sound = sound.to_vec();
        level(&mut sound);
        let file = wav(&sound);
        let mut text = post(port, &path, &file, hint, language)?;
        // A hint can make it skip what was said. Then it is asked again without, and the longer answer counts.
        if !hint.is_empty() && too_few(&text, speech_seconds(&sound)) {
            let plain = post(port, &path, &file, "", language)?;
            if plain.split_whitespace().count() > text.split_whitespace().count() {
                text = plain;
            }
        }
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

/// Linux didn't even start a shell: not Whisper's fault, and nothing else new works then either.
#[derive(Debug)]
struct Silent;
impl std::fmt::Display for Silent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Linux isn't answering, so nothing can be written down. Your sessions go on. If it stays like this, restart the computer.")
    }
}
impl std::error::Error for Silent {}

/// Fewer words than anybody says in that time: slow speech has about two in a second.
fn too_few(text: &str, spoken: f32) -> bool {
    spoken > 2.0 && (text.split_whitespace().count() as f32) < spoken
}

/// Send a WAV file to Whisper through `curl` in WSL, and take its words. `language`: two letters, or `auto`; one the model
/// can't do (an English-only one) is no error.
fn post(port: u16, path: &str, wav: &[u8], hint: &str, language: &str) -> Result<String> {
    let url = format!("http://127.0.0.1:{port}/{path}/inference");
    let mut c = marigold_core::paths::linux_command("curl");
    c.args(["-sS", "--fail-with-body", "--max-time", "120", "-F", "file=@-", "-F", "response_format=text", "--form-string", &format!("prompt={hint}"), "--form-string", &format!("language={language}"), &url]);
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
    let mut c = marigold_core::paths::linux_command("sh");
    c.args(["-c", START, "sh", &model(), &port.to_string(), path]);
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().context("could not start WSL")?;
    let hold = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = BufReader::new(stdout);
        for _ in 0..2 {
            let mut line = String::new();
            let _ = out.read_line(&mut line);
            let _ = tx.send(line);
        }
    });
    let server = Server { child, hold: Some(hold), port, path: path.into() };
    if matches!(rx.recv_timeout(ANSWER), Err(std::sync::mpsc::RecvTimeoutError::Timeout)) {
        return Err(Silent.into());
    }
    match rx.recv_timeout(Duration::from_secs(60)) {
        Ok(line) if line.trim() == "ready" => {
            // The first time on the graphics card takes seconds: spend them on a second of silence.
            post(port, path, &wav(&vec![0.0; RATE as usize]), "", "en")?;
            Ok(server)
        }
        Ok(line) if !line.trim().is_empty() => Err(anyhow!("{}", line.trim())),
        _ => Err(anyhow!("Whisper did not start within a minute")), // dropping it stops it
    }
}

// ---------------------------------------------------------------------------
// The microphone
// ---------------------------------------------------------------------------

/// What was recorded and not yet taken, as it came from the device.
#[derive(Default)]
pub struct Clip {
    pub samples: Vec<f32>,
    pub channels: u16,
    pub rate: u32,
    pub device: String,
    /// The microphone went away while it listened.
    pub gone: bool,
}

impl Clip {
    /// Take the sound out, at [`RATE`]. In whole tenths of a second, so that the pieces fit together, unless it is the `last`.
    pub fn take(&mut self, last: bool) -> Vec<f32> {
        let tenth = (self.rate as usize / 10 * self.channels.max(1) as usize).max(1);
        let n = if last { self.samples.len() } else { self.samples.len() / tenth * tenth };
        let rest = self.samples.split_off(n);
        to_whisper(&std::mem::replace(&mut self.samples, rest), self.channels, self.rate)
    }

    pub fn seconds(&self) -> f32 {
        self.samples.len() as f32 / (self.rate.max(1) as f32 * self.channels.max(1) as f32)
    }
}

/// The microphone while it records. Its own thread owns the device stream
/// (it may not move between threads); dropping this ends it.
pub struct Recording {
    stop: std::sync::mpsc::Sender<()>,
    done: std::sync::mpsc::Receiver<()>,
    /// Grows while it records.
    pub clip: Arc<Mutex<Clip>>,
}

impl Recording {
    /// Start recording from Windows' default microphone (`MARIGOLD_VOICE_DEVICE`: one whose name contains that).
    /// `meter` gets the loudness about 15 times a second.
    pub fn start(meter: impl Fn(f32) + Send + 'static) -> Result<Recording> {
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let (done_tx, done) = std::sync::mpsc::channel();
        let (opened_tx, opened) = std::sync::mpsc::channel::<Result<()>>();
        let clip = Arc::new(Mutex::new(Clip::default()));
        let to = clip.clone();
        std::thread::Builder::new().name("microphone".into()).spawn(move || {
            record(stopped, to, meter, |r| drop(opened_tx.send(r)));
            let _ = done_tx.send(());
        })?;
        opened.recv().map_err(|_| anyhow!("the microphone did not open"))??;
        Ok(Recording { stop, done, clip })
    }

    /// Stop. What wasn't taken yet is still in `clip`.
    pub fn stop(&self) {
        let _ = self.stop.send(());
        let _ = self.done.recv_timeout(Duration::from_secs(5));
    }
}

#[cfg(windows)]
fn record(stopped: std::sync::mpsc::Receiver<()>, clip: Arc<Mutex<Clip>>, meter: impl Fn(f32) + Send + 'static, opened: impl FnOnce(Result<()>)) {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let setup = || -> Result<cpal::Stream> {
        let host = cpal::default_host();
        let device = match std::env::var("MARIGOLD_VOICE_DEVICE") {
            Ok(want) => host.input_devices()?.find(|d| d.name().is_ok_and(|n| n.contains(&want))).with_context(|| format!("no microphone called {want}"))?,
            Err(_) => host.default_input_device().context("Windows has no microphone set (Settings > System > Sound > Input)")?,
        };
        let name = device.name().unwrap_or_else(|_| "the microphone".into());
        let config = device.default_input_config().with_context(|| format!("{name} can't be opened"))?;
        let (channels, rate) = (config.channels(), config.sample_rate().0);
        *clip.lock().unwrap() = Clip { samples: Vec::with_capacity(rate as usize * channels as usize * 10), channels, rate, device: name.clone(), gone: false };
        let ended = clip.clone();
        let (mut since, mut chunk) = (Instant::now(), Vec::<f32>::new());
        let mut take = move |data: &[f32]| {
            clip.lock().unwrap().samples.extend_from_slice(data);
            chunk.extend_from_slice(data);
            if since.elapsed() >= Duration::from_millis(66) {
                meter(loudness(&chunk));
                chunk.clear();
                since = Instant::now();
            }
        };
        // Said once, and then nothing more comes from it.
        let err = move |_| ended.lock().unwrap().gone = true;
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_input_stream(&config.into(), move |d: &[f32], _: &_| take(d), err, None),
            cpal::SampleFormat::I16 => device.build_input_stream(&config.into(), move |d: &[i16], _: &_| take(&d.iter().map(|s| *s as f32 / 32768.0).collect::<Vec<_>>()), err, None),
            cpal::SampleFormat::I32 => device.build_input_stream(&config.into(), move |d: &[i32], _: &_| take(&d.iter().map(|s| *s as f32 / 2_147_483_648.0).collect::<Vec<_>>()), err, None),
            f => bail!("{name} sends sound as {f:?}, which this can't read"),
        }
        .with_context(|| format!("{name} can't be opened"))?;
        stream.play().with_context(|| format!("{name} did not start"))?;
        Ok(stream)
    };
    match setup() {
        Ok(stream) => {
            opened(Ok(()));
            // Until it is stopped, or whoever wanted it is gone.
            let _ = stopped.recv_timeout(LONGEST + Duration::from_secs(1));
            drop(stream);
        }
        Err(e) => opened(Err(e)),
    }
}

#[cfg(not(windows))]
fn record(_: std::sync::mpsc::Receiver<()>, _: Arc<Mutex<Clip>>, _: impl Fn(f32) + Send + 'static, opened: impl FnOnce(Result<()>)) {
    opened(Err(anyhow!("talking works in the Windows app only")));
}

/// Why there are no words.
pub fn nothing(sound: bool, device: &str) -> String {
    if sound {
        "Nothing was heard. Hold the key while you talk.".into()
    } else {
        format!("No sound came from {device}. Is it muted, or is another microphone the one Windows uses?")
    }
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
    fn a_skipped_sentence_is_noticed() {
        assert!(too_few("The second thing is the website.", 11.0));
        assert!(!too_few("Open the solver file and check the boundary conditions at the left support", 6.0));
        assert!(!too_few("Yes.", 0.6));
    }

    #[test]
    fn meter_scale() {
        assert_eq!(loudness(&[]), 0.0);
        assert_eq!(loudness(&[0.0; 100]), 0.0);
        assert!(loudness(&tone(RATE, 0.1, 0.3)) > 0.7);
    }

    #[test]
    fn no_words_say_why() {
        assert!(nothing(false, "Microphone Array").contains("Microphone Array"));
        assert!(nothing(true, "Microphone Array").contains("Nothing was heard"));
    }

    #[test]
    fn taking_sound_in_pieces_changes_nothing() {
        for (rate, channels) in [(48_000u32, 2u16), (44_100, 1), (16_000, 1)] {
            let all = tone(rate, 1.23, 0.4);
            let mut clip = Clip { channels, rate, ..Default::default() };
            let mut got = Vec::new();
            for part in all.chunks(rate as usize / 7) {
                clip.samples.extend_from_slice(part);
                got.extend(clip.take(false));
            }
            got.extend(clip.take(true));
            assert!(clip.samples.is_empty());
            let whole = to_whisper(&all, channels, rate);
            assert!(got.len().abs_diff(whole.len()) <= 1, "{} {}", got.len(), whole.len());
        }
    }

    /// `said` seconds of voice, then `pause` seconds of quiet, for each pair.
    fn talk(parts: &[(f32, f32)]) -> Vec<f32> {
        parts.iter().flat_map(|(said, pause)| [tone(RATE, *said, 0.2), vec![0.0; (RATE as f32 * pause) as usize]].concat()).collect()
    }

    #[test]
    fn a_long_talk_is_cut_at_its_longest_pause() {
        assert_eq!(cut(&talk(&[(5.0, 1.0), (10.0, 0.4)])), None, "short enough");
        // 8 s, a short breath, 6 s, a long one, 7 s.
        let at = cut(&talk(&[(8.0, 0.4), (6.0, 1.0), (7.0, 0.0)])).unwrap() as f32 / RATE as f32;
        assert!((14.4..15.4).contains(&at), "{at}");
        assert_eq!(cut(&tone(RATE, 22.0, 0.2)), None, "a pause may still come");
        let at = cut(&tone(RATE, 29.0, 0.2)).unwrap() as f32 / RATE as f32;
        assert!((12.0..28.0).contains(&at), "{at}");
    }

    #[test]
    fn nothing_said_is_lost_however_long() {
        // Five minutes, coming in as it is said. The "words" are how long each piece was.
        let all = talk(&(0..60).map(|i| (3.0 + (i % 4) as f32 * 0.5, 0.5)).collect::<Vec<_>>());
        let mut s = Script::default();
        let (mut longest, mut last, mut kept) = (0.0f32, String::new(), 0);
        for part in all.chunks(RATE as usize * 2) {
            s.add(part.to_vec());
            last = s.write(|p, _| {
                longest = longest.max(p.len() as f32 / RATE as f32);
                Ok(p.len().to_string())
            }).unwrap();
            // What is finished stays as it was read.
            let done = s.done.split(' ').filter(|w| !w.is_empty()).count();
            assert!(done >= kept);
            kept = done;
        }
        assert!(longest <= 30.0, "{longest}");
        assert!(kept > 8, "{kept}");
        let written: usize = last.split(' ').map(|n| n.parse::<usize>().unwrap()).sum();
        assert_eq!(written, all.len());
    }

    #[test]
    fn an_error_loses_no_sound() {
        let mut s = Script::default();
        s.add(talk(&[(8.0, 0.4), (6.0, 1.0), (7.0, 0.0)]));
        assert!(s.write(|_, _| bail!("gone")).is_err());
        assert_eq!(s.write(|_, before| Ok(if before.is_empty() { "one".into() } else { "two".into() })).unwrap(), "one two");
    }

    #[test]
    fn silence_is_never_sent() {
        let mut s = Script::default();
        s.add(vec![0.0; RATE as usize * 40]);
        assert_eq!(s.write(|_, _| panic!("sent")).unwrap(), "");
        assert!(!s.sound);
    }

    #[test]
    fn the_hint_is_plain_and_short() {
        let h = hint("Footbridge, \"$(x)\"", &format!("{} the last words", "word ".repeat(200)));
        assert!(h.ends_with("the last words") && h.contains("Footbridge") && !h.contains(['"', '$', '(']));
        assert!(h.len() < 900 && !h.contains(" ord "), "{h}");
    }

    /// Needs whisper-server and the model; uses the graphics card for some seconds. A talk comes in as if it were said now,
    /// but faster, and what was read on the way and at the end is printed.
    /// `MARIGOLD_VOICE_WAV=/path/to/speech.wav cargo test -- --ignored --nocapture whisper_writes_while_you_talk`
    #[test]
    #[ignore]
    fn whisper_writes_while_you_talk() {
        let (samples, channels, rate) = read_wav(&std::fs::read(std::env::var("MARIGOLD_VOICE_WAV").expect("MARIGOLD_VOICE_WAV")).unwrap()).unwrap();
        let w = Whisper::default();
        let starting = w.clone();
        let t = std::thread::spawn(move || starting.ready());
        std::thread::sleep(Duration::from_millis(300));
        assert!(!w.running(), "not running while it starts, and the question did not wait");
        t.join().unwrap().unwrap();
        let (mut clip, mut script) = (Clip { channels, rate, ..Default::default() }, Script::default());
        let words = std::env::var("MARIGOLD_VOICE_WORDS").unwrap_or_default();
        let mut fewest = 1.0f32;
        let (step, mut text, mut slowest) = (rate as usize * channels as usize * 3, String::new(), 0.0f32);
        let parts = samples.chunks(step).collect::<Vec<_>>();
        for (i, part) in parts.iter().enumerate() {
            clip.samples.extend_from_slice(part);
            script.add(clip.take(i + 1 == parts.len()));
            let t = Instant::now();
            let was = text.split_whitespace().count() as f32;
            text = script.write(|p, before| w.transcribe(p, &hint(&words, before), "en")).unwrap();
            // More was said, so there are more words; a few may change at the end.
            if was > 0.0 {
                fewest = fewest.min((text.split_whitespace().count() as f32 + 3.0) / was);
            }
            slowest = slowest.max(t.elapsed().as_secs_f32());
            if i % 5 == 0 {
                println!("after {:>3} s ({:.1} s): …{}", (i + 1) * 3, t.elapsed().as_secs_f32(), text.chars().rev().take(70).collect::<Vec<_>>().iter().rev().collect::<String>());
            }
        }
        println!("slowest {slowest:.1} s\n{text}");
        if let Ok(out) = std::env::var("MARIGOLD_VOICE_OUT") {
            std::fs::write(out, &text).unwrap();
        }
        assert!(fewest >= 1.0, "an update lost words: {fewest}");
        assert!(text.to_lowercase().contains("tests"));
        assert!(w.running());
        w.stop_if_idle(Duration::ZERO);
        assert!(!w.running());
    }
}
