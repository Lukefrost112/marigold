//! Client side of the keeper protocol.

#[cfg(unix)]
use crate::paths;
use crate::proto::{self, Request, Response};
use anyhow::{Context, Result, bail};
use std::io::{BufRead, BufReader, Write};

/// One connection to the keeper. On Linux the keeper's Unix socket; on Windows a
/// `wsl.exe ... marigold pipe` process that relays to it (see [`crate::bridge`]).
#[cfg(unix)]
pub type Stream = std::os::unix::net::UnixStream;
#[cfg(not(unix))]
pub type Stream = wsl::WslStream;

#[cfg(unix)]
use std::os::unix::net::UnixStream;
#[cfg(unix)]
use std::path::Path;
#[cfg(unix)]
use std::time::{Duration, Instant};

/// Connect to the keeper, starting it in the background if it is not running.
#[cfg(not(unix))]
pub fn connect() -> Result<Stream> {
    wsl::WslStream::pipe()
}

/// Same as [`connect`] on Windows (the relay starts the keeper if needed).
#[cfg(not(unix))]
pub fn connect_existing() -> Result<Stream> {
    connect()
}

/// Connect to the keeper, starting it in the background if it is not running.
#[cfg(unix)]
pub fn connect() -> Result<UnixStream> {
    let mut socket = paths::socket_path();
    if let Ok(s) = UnixStream::connect(&socket) {
        return Ok(s);
    }
    if crate::before::forget_dead_socket(&socket) {
        socket = paths::socket_path();
    }
    start_keeper(&socket)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(s) = UnixStream::connect(&socket) {
            return Ok(s);
        }
        if Instant::now() > deadline {
            bail!(
                "marigold-keeper did not start; see {} for its log",
                paths::log_path().display()
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Connect without auto-starting (used by the GUI's status poll and by `marigold ls`
/// when you only want to look).
#[cfg(unix)]
pub fn connect_existing() -> Result<UnixStream> {
    let socket = paths::socket_path();
    UnixStream::connect(&socket).with_context(|| format!("marigold-keeper is not running ({})", socket.display()))
}

/// Start `marigold-keeper` fully detached: its own session (setsid), no terminal,
/// output to the log file. Closing the terminal that started it does nothing to it.
#[cfg(unix)]
pub fn start_keeper(socket: &Path) -> Result<()> {
    use std::os::unix::process::CommandExt;
    let bin = paths::sibling_binary("marigold-keeper").context("marigold-keeper binary not found next to marigold or on PATH")?;
    let log = paths::log_path();
    if let Some(dir) = log.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let logf = std::fs::OpenOptions::new().create(true).append(true).open(&log)?;
    let mut cmd = std::process::Command::new(bin);
    cmd.arg("--socket")
        .arg(socket)
        .stdin(std::process::Stdio::null())
        .stdout(logf.try_clone()?)
        .stderr(logf)
        .env_remove("MARIGOLD_SOCKET");
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = cmd.spawn().context("could not start marigold-keeper")?;
    // Reap it in the background if it exits early (e.g. "already running").
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn send(mut stream: &Stream, req: &Request) -> Result<()> {
    let mut line = serde_json::to_vec(req)?;
    line.push(b'\n');
    stream.write_all(&line)?;
    Ok(())
}

/// What came back, as an answer. `Err` with `true`: these aren't the keeper's words but wsl.exe's own ("the service did not
/// respond"), so the question never got there and may be asked again. Half an answer may have been carried out: never again.
#[cfg(any(test, not(unix)))]
fn answer_of(line: &str) -> std::result::Result<Response, (bool, anyhow::Error)> {
    let line = line.replace('\0', "");
    let line = line.trim();
    serde_json::from_str(line).map_err(|_| match line {
        "" => (true, anyhow::anyhow!("Linux gave an empty answer")),
        l if l.starts_with('{') => (false, anyhow::anyhow!("Linux stopped in the middle of its answer")),
        l => (true, anyhow::anyhow!("Linux isn't answering. Windows says: {}", l.chars().take(300).collect::<String>())),
    })
}

/// Whether a question may be asked again when the line broke. One that got through and only lost its answer may have been
/// carried out: asked again, a message would be typed twice. Looking twice does no harm.
#[cfg(any(test, not(unix)))]
fn again(req: &Request, got_through: bool) -> bool {
    !got_through || matches!(req, Request::List | Request::Status { .. } | Request::Peek { .. })
}

fn read_response(reader: &mut BufReader<Stream>) -> Result<Response> {
    let mut line = String::new();
    reader.read_line(&mut line)?;
    if line.is_empty() {
        bail!("keeper closed the connection");
    }
    Ok(serde_json::from_str(line.trim())?)
}

/// One request, one response. Errors from the keeper become `Err`.
pub fn request_on(stream: Stream, req: &Request) -> Result<Response> {
    send(&stream, req)?;
    let mut reader = BufReader::new(stream);
    let resp = read_response(&mut reader)?;
    if !resp.ok {
        bail!("{}", resp.error.clone().unwrap_or_else(|| "unknown error".into()));
    }
    Ok(resp)
}

/// One request, starting the keeper if needed. On Windows it goes through the
/// shared long-lived `marigold bridge` instead of a new connection each time.
pub fn request(req: &Request) -> Result<Response> {
    #[cfg(unix)]
    {
        request_on(connect()?, req)
    }
    #[cfg(not(unix))]
    {
        wsl::bridge_request(req)
    }
}

/// One request without starting the keeper (the GUI's status poll). On Windows
/// the bridge starts it anyway: the window being open means you want it.
pub fn request_existing(req: &Request) -> Result<Response> {
    #[cfg(unix)]
    {
        request_on(connect_existing()?, req)
    }
    #[cfg(not(unix))]
    {
        wsl::bridge_request(req)
    }
}

/// Make sure the keeper runs (starts it if not).
pub fn ensure_keeper() -> Result<()> {
    request(&Request::List).map(|_| ())
}

fn shutdown(s: &Stream) {
    #[cfg(unix)]
    {
        let _ = s.shutdown(std::net::Shutdown::Both);
    }
    #[cfg(not(unix))]
    {
        s.close_write();
    }
}

/// An attached session: read `OUTPUT`/`EXIT` frames from `reader`, send input with
/// [`Attached::send_input`].
pub struct Attached {
    pub info: proto::SessionInfo,
    pub reader: BufReader<Stream>,
    writer: Stream,
}

impl Attached {
    pub fn send_input(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        proto::write_frame(&mut self.writer, proto::INPUT, bytes)
    }
    pub fn resize(&mut self, cols: u16, rows: u16) -> std::io::Result<()> {
        proto::write_frame(&mut self.writer, proto::RESIZE, &proto::resize_payload(cols, rows))
    }
    pub fn detach(&mut self) {
        let _ = proto::write_frame(&mut self.writer, proto::DETACH, &[]);
        shutdown(&self.writer);
    }
    /// A second handle for writing from another thread.
    pub fn writer(&self) -> Result<AttachWriter> {
        Ok(AttachWriter(self.writer.try_clone()?))
    }
}

pub struct AttachWriter(Stream);

impl AttachWriter {
    pub fn send_input(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        proto::write_frame(&mut self.0, proto::INPUT, bytes)
    }
    pub fn resize(&mut self, cols: u16, rows: u16) -> std::io::Result<()> {
        proto::write_frame(&mut self.0, proto::RESIZE, &proto::resize_payload(cols, rows))
    }
    pub fn detach(&mut self) {
        let _ = proto::write_frame(&mut self.0, proto::DETACH, &[]);
        shutdown(&self.0);
    }
}

pub fn attach(name: &str, cols: u16, rows: u16) -> Result<Attached> {
    let stream = connect()?;
    send(&stream, &Request::Attach { name: name.to_string(), cols, rows })?;
    let writer = stream.try_clone()?;
    let mut reader = BufReader::new(stream);
    let resp = read_response(&mut reader)?;
    if !resp.ok {
        bail!("{}", resp.error.unwrap_or_default());
    }
    Ok(Attached { info: resp.session.context("keeper sent no session info")?, reader, writer })
}

/// Where the helper is inside Linux.
#[cfg(not(unix))]
pub fn linux_helper() -> String {
    wsl::helper()
}

/// Another program of Marigold's, which lies beside `marigold` in Linux.
pub fn run_beside(program: &str, args: &[&str]) -> Result<String> {
    #[cfg(unix)]
    {
        let out = std::process::Command::new(program).args(args).stdin(std::process::Stdio::null()).output()?;
        if !out.status.success() {
            bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
    #[cfg(not(unix))]
    {
        let helper = wsl::helper();
        run_in_wsl(&format!("{}/{program}", helper.rsplit_once('/').map_or("", |p| p.0)), args)
    }
}

/// Run the helper inside Linux for one answer (`where`, `setup`): what it printed.
#[cfg(not(unix))]
pub fn run_helper(args: &[&str]) -> Result<String> {
    run_in_wsl(&wsl::helper(), args)
}

#[cfg(not(unix))]
fn run_in_wsl(program: &str, args: &[&str]) -> Result<String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("wsl.exe")
        .args(["-d", &crate::paths::wsl_distro(), "--exec", program])
        .args(args)
        .stdin(std::process::Stdio::null())
        .creation_flags(0x0800_0000)
        .output()
        .context("could not start wsl.exe")?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(if out.stderr.is_empty() { &out.stdout } else { &out.stderr }).replace('\0', "").trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The Windows side of the keeper connection: `wsl.exe` relays (see [`crate::bridge`]).
#[cfg(not(unix))]
pub mod wsl {
    use crate::proto::{Request, Response};
    use anyhow::{Context, Result, bail};
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::windows::process::CommandExt;
    use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
    use std::sync::{Arc, Mutex};

    /// Don't flash a console window for each relay.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    /// Where the helper is inside Linux.
    pub fn helper() -> String {
        std::env::var("MARIGOLD_WSL_PROGRAM").unwrap_or_else(|_| format!("{}/.local/bin/marigold", crate::paths::linux_home()))
    }

    /// `wsl.exe -d <distro> -- <marigold> <what>`. `MARIGOLD_WSL_PROGRAM` overrides the
    /// Linux path of `marigold` (default `~/.local/bin/marigold`).
    fn relay(what: &str) -> Result<Child> {
        let marigold = helper();
        Command::new("wsl.exe")
            .args(["-d", &crate::paths::wsl_distro(), "--", &marigold, what])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .context("could not start wsl.exe")
    }

    struct Inner {
        child: Mutex<Child>,
        stdin: Mutex<Option<ChildStdin>>,
        stdout: Mutex<ChildStdout>,
    }

    impl Drop for Inner {
        fn drop(&mut self) {
            self.stdin.lock().unwrap().take();
            if let Ok(mut c) = self.child.lock() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }

    /// One keeper connection = one `marigold pipe` process. Clones share it, so one
    /// thread can read while another writes (like a cloned socket).
    #[derive(Clone)]
    pub struct WslStream(Arc<Inner>);

    impl WslStream {
        pub fn pipe() -> Result<Self> {
            let mut child = relay("pipe")?;
            let stdin = child.stdin.take().context("no stdin")?;
            let stdout = child.stdout.take().context("no stdout")?;
            Ok(Self(Arc::new(Inner { child: Mutex::new(child), stdin: Mutex::new(Some(stdin)), stdout: Mutex::new(stdout) })))
        }
        pub fn try_clone(&self) -> std::io::Result<Self> {
            Ok(self.clone())
        }
        /// Close our side: the relay then closes the keeper connection.
        pub fn close_write(&self) {
            self.0.stdin.lock().unwrap().take();
        }
    }

    impl Read for WslStream {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.0.stdout.lock().unwrap().read(buf)
        }
    }
    impl Read for &WslStream {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.0.stdout.lock().unwrap().read(buf)
        }
    }
    fn write_to(s: &WslStream, buf: &[u8]) -> std::io::Result<usize> {
        match s.0.stdin.lock().unwrap().as_mut() {
            Some(w) => w.write(buf),
            None => Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "closed")),
        }
    }
    fn flush_to(s: &WslStream) -> std::io::Result<()> {
        match s.0.stdin.lock().unwrap().as_mut() {
            Some(w) => w.flush(),
            None => Ok(()),
        }
    }
    impl Write for WslStream {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            write_to(self, buf)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            flush_to(self)
        }
    }
    impl Write for &WslStream {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            write_to(self, buf)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            flush_to(self)
        }
    }

    /// The shared `marigold bridge` process for short requests. Started on first use;
    /// started again once if it died (WSL restarted, ...). Holding it open also
    /// keeps WSL, and so the sessions, running while Marigold is open.
    struct Bridge {
        _child: Child,
        stdin: ChildStdin,
        stdout: BufReader<ChildStdout>,
    }

    static BRIDGE: Mutex<Option<Bridge>> = Mutex::new(None);

    fn start_bridge() -> Result<Bridge> {
        let mut child = relay("bridge")?;
        let stdin = child.stdin.take().context("no stdin")?;
        let stdout = BufReader::new(child.stdout.take().context("no stdout")?);
        Ok(Bridge { _child: child, stdin, stdout })
    }

    /// `Err` with `true`: the question went out whole, and the line broke before its answer.
    fn ask(b: &mut Bridge, line: &str) -> std::result::Result<String, (bool, anyhow::Error)> {
        // In one piece, its end included: without that end nothing is carried out.
        b.stdin.write_all(format!("{line}\n").as_bytes()).map_err(|e| (false, e.into()))?;
        let lost = || (true, anyhow::anyhow!("The connection to Linux broke off. This may have arrived all the same: look before you do it again"));
        b.stdin.flush().map_err(|_| lost())?;
        let mut answer = String::new();
        match b.stdout.read_line(&mut answer) {
            Ok(n) if n > 0 => Ok(answer),
            _ => Err(lost()),
        }
    }

    pub fn bridge_request(req: &Request) -> Result<Response> {
        let line = serde_json::to_string(req)?;
        let mut guard = BRIDGE.lock().unwrap();
        let answer = match guard.as_mut().map(|b| ask(b, &line)) {
            Some(Ok(a)) => a,
            Some(Err((through, e))) if !super::again(req, through) => {
                *guard = None;
                return Err(e);
            }
            _ => {
                *guard = None;
                let mut new = start_bridge()?;
                let a = ask(&mut new, &line).map_err(|(_, e)| e)?;
                *guard = Some(new);
                a
            }
        };
        let resp = match super::answer_of(&answer) {
            Ok(r) => r,
            Err((unheard, e)) => {
                // This bridge is no good any more. One new try, and else the next question starts another.
                *guard = None;
                if !unheard { return Err(e) }
                let mut new = start_bridge()?;
                let r = super::answer_of(&ask(&mut new, &line).map_err(|(_, e)| e)?).map_err(|(_, e)| e)?;
                *guard = Some(new);
                r
            }
        };
        if !resp.ok {
            bail!("{}", resp.error.clone().unwrap_or_else(|| "unknown error".into()));
        }
        Ok(resp)
    }
}

#[cfg(test)]
mod answers {
    use super::{answer_of, again};
    use crate::proto::Request;

    #[test]
    fn a_message_that_may_have_arrived_is_not_sent_again() {
        let say = Request::Input { name: "a".into(), text: "hello".into(), enter: true, expect: None };
        assert!(again(&say, false) && !again(&say, true));
        assert!(!again(&Request::Kill { name: "a".into() }, true));
        assert!(again(&Request::List, true) && again(&Request::Peek { name: "a".into() }, true));
    }

    #[test]
    fn what_wsl_says_itself_is_no_answer_and_is_said_in_words() {
        assert!(answer_of("{\"ok\":true}\n").is_ok());
        let (again, e) = answer_of("T\0h\0e\0 \0s\0e\0r\0v\0i\0c\0e\0\r\0\n").unwrap_err();
        assert!(again && e.to_string().ends_with("Windows says: The service"), "{e}");
        assert!(answer_of("\r\n").unwrap_err().0);
        // Cut off: it may have been done.
        let (again, e) = answer_of("{\"ok\":tr").unwrap_err();
        assert!(!again && !e.to_string().contains("expected"), "{e}");
    }
}
