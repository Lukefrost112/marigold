//! `marigold-remote help`: a job of the owner's, in the guest's own Linux. Marigold's window there starts it and holds its other end;
//! when that goes, so does everything here. Three parts: this one watches from outside, `help-in` unpacks and runs in the separated
//! space, and a small proxy lets package hosts through. All that reads or writes the job's files is inside: a job before this one can
//! have left a link there that leads out.
use crate::frames::{self, End, Job, Limits, One};
use anyhow::{Context, Result, bail};
use serde_json::json;
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Where packages come from. Not github.com: what can be sent there can be anything.
const HOSTS: [&str; 7] = ["index.crates.io", "static.crates.io", "registry.npmjs.org", "registry.yarnpkg.com", "pypi.org", "files.pythonhosted.org", "proxy.golang.org"];
const PROXY: u16 = 3128;
/// `--disable-userns` came with it.
const BWRAP: (u32, u32) = (0, 8);

fn root() -> PathBuf {
    std::env::var_os("MARIGOLD_HELP_DIR").map_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache/marigold/help"), Into::into)
}

fn folder(d: &Path) -> std::io::Result<()> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(d)
}

/// The place of one project of one owner. What was built there stays, for next time.
fn place(l: &Limits, project: &str) -> Result<PathBuf> {
    let name: String = project.chars().filter(|c| c.is_ascii_alphanumeric()).take(30).collect();
    let id = blake3::hash(format!("{}\n{project}\n{}", l.owner, l.apart).as_bytes()).to_hex();
    let d = root().join(format!("{name}-{}", &id[..16]));
    // Each is a folder of its own to the job, and what is around them it doesn't see: it can't put a link in their place.
    for s in ["src", "home", "tmp", "shm", "net"] { folder(&d.join(s))?; }
    Ok(d)
}

fn bwrap() -> Result<()> {
    const HOW: &str = "a separated space needs bubblewrap 0.8 or newer (in Debian or Ubuntu: sudo apt install bubblewrap)";
    let out = Command::new("bwrap").arg("--version").output().map_err(|_| anyhow::anyhow!(HOW))?;
    let v = String::from_utf8_lossy(&out.stdout).into_owned();
    let mut n = v.split_whitespace().last().unwrap_or("").split('.').map(|x| x.parse::<u32>().unwrap_or(0));
    if (n.next().unwrap_or(0), n.next().unwrap_or(0)) < BWRAP { bail!("{HOW}; here it is {}", v.trim()) }
    Ok(())
}

/// What a job may ask of the kernel: no sockets but ordinary ones (Windows is reachable over another kind, which no network
/// namespace holds back), and none of the ways to more rights.
fn filter() -> Vec<u8> {
    #[cfg(target_arch = "x86_64")]
    const ARCH: u32 = 0xc000_003e;
    #[cfg(target_arch = "aarch64")]
    const ARCH: u32 = 0xc000_00b7;
    const KILL: u32 = 0x8000_0000;
    const NO: u32 = 0x0005_0000;
    let mut f: Vec<(u16, u8, u8, u32)> = vec![(0x20, 0, 0, 4), (0x15, 1, 0, ARCH), (0x06, 0, 0, KILL), (0x20, 0, 0, 0)];
    #[cfg(target_arch = "x86_64")]
    f.extend([(0x35, 0, 1, 0x4000_0000), (0x06, 0, 0, KILL)]);
    for n in [
        libc::SYS_keyctl, libc::SYS_add_key, libc::SYS_request_key, libc::SYS_bpf, libc::SYS_perf_event_open, libc::SYS_userfaultfd, libc::SYS_mount, libc::SYS_umount2, libc::SYS_pivot_root, libc::SYS_setns,
        libc::SYS_unshare, libc::SYS_open_by_handle_at, libc::SYS_kexec_load, libc::SYS_init_module, libc::SYS_finit_module, libc::SYS_delete_module, libc::SYS_ptrace, libc::SYS_process_vm_readv,
        // It makes sockets of any kind, past this filter.
        libc::SYS_io_uring_setup,
    ] {
        f.extend([(0x15, 0, 1, n as u32), (0x06, 0, 0, NO | libc::EPERM as u32)]);
    }
    f.extend([(0x15, 1, 0, libc::SYS_socket as u32), (0x06, 0, 0, 0x7fff_0000), (0x20, 0, 0, 16)]);
    for fam in [libc::AF_UNIX, libc::AF_INET, libc::AF_INET6, libc::AF_NETLINK] { f.extend([(0x15, 0, 1, fam as u32), (0x06, 0, 0, 0x7fff_0000)]); }
    f.push((0x06, 0, 0, NO | libc::EAFNOSUPPORT as u32));
    f.iter().flat_map(|(c, t, e, k)| [c.to_ne_bytes().to_vec(), vec![*t, *e], k.to_ne_bytes().to_vec()].concat()).collect()
}

/// The program that unpacks and runs, in its space. `args`: what it is told besides.
fn inside(d: &Path, l: &Limits, args: &[&str]) -> Result<Command> {
    let me = std::env::current_exe()?;
    let home = PathBuf::from(std::env::var_os("HOME").context("no home folder")?);
    let mut c;
    if l.apart {
        bwrap()?;
        c = Command::new("bwrap");
        c.args(["--unshare-user", "--unshare-all", "--disable-userns", "--die-with-parent", "--new-session", "--as-pid-1", "--clearenv", "--cap-drop", "ALL", "--hostname", "helper", "--ro-bind", "/usr", "/usr"]);
        for p in ["/bin", "/sbin", "/lib", "/lib64", "/lib32"] {
            match std::fs::read_link(p) { Ok(to) => { c.arg("--symlink").arg(to).arg(p); } Err(_) => { c.args(["--ro-bind-try", p, p]); } }
        }
        for p in ["alternatives", "ssl", "ca-certificates", "pki", "ld.so.cache", "ld.so.conf", "ld.so.conf.d", "localtime", "mime.types", "protocols", "services", "fonts", "gitconfig", "java-17-openjdk", "java-21-openjdk", "python3"] {
            let p = format!("/etc/{p}");
            c.args(["--ro-bind-try", &p, &p]);
        }
        c.args(["--proc", "/proc", "--dev", "/dev"]);
        for (from, to) in [("shm", "/dev/shm"), ("tmp", "/tmp"), ("src", "/work/src"), ("home", "/work/home")] { c.arg("--bind").arg(d.join(from)).arg(to); }
        c.arg("--ro-bind").arg(d.join("net")).arg("/run/marigold").arg("--ro-bind").arg(&me).arg("/run/helper");
        // Tools that live in the home folder. Only their programs: what they keep about the person isn't there.
        let mut path = String::new();
        let node = std::fs::read_dir(home.join(".nvm/versions/node")).into_iter().flatten().flatten().map(|e| e.path()).max_by_key(|p| version(p));
        for (from, to, bin) in [(Some(home.join(".cargo/bin")), "/tools/cargo", "/tools/cargo:"), (Some(home.join(".rustup")), "/tools/rustup", ""), (node, "/tools/node", "/tools/node/bin:"), (Some(home.join(".bun/bin")), "/tools/bun", "/tools/bun:"), (Some(home.join("go/go")), "/tools/go", "/tools/go/bin:")] {
            if let Some(f) = from.filter(|f| f.is_dir()) { c.arg("--ro-bind").arg(f).arg(to); path += bin; }
        }
        c.args(["--remount-ro", "/dev", "--remount-ro", "/", "--chdir", "/work/src"]);
        let proxy = format!("http://127.0.0.1:{PROXY}");
        for (k, v) in [
            ("PATH", format!("{path}/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin").as_str()), ("HOME", "/work/home"), ("USER", "helper"), ("LANG", "C.UTF-8"), ("TERM", "dumb"), ("RUSTUP_HOME", "/tools/rustup"), ("CARGO_HOME", "/work/home/.cargo"),
            ("https_proxy", &proxy), ("HTTPS_PROXY", &proxy), ("http_proxy", &proxy), ("HTTP_PROXY", &proxy), ("npm_config_audit", "false"), ("npm_config_fund", "false"), ("CI", "1"),
            ("HELP_SRC", "/work/src"), ("HELP_HOME", "/work/home"), ("HELP_APART", "1"),
        ] { c.args(["--setenv", k, v]); }
        let mut seccomp = tempfile(&filter())?;
        std::io::Seek::rewind(&mut seccomp)?;
        c.arg("--seccomp").arg(seccomp.as_raw_fd().to_string()).args(["--", "/run/helper", "help-in"]).args(args);
        // SAFETY: one call on a descriptor that lives as long as the closure does.
        unsafe { c.pre_exec(move || if libc::fcntl(seccomp.as_raw_fd(), libc::F_SETFD, 0) == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }); }
    } else {
        c = Command::new(me);
        c.arg("help-in").args(args).current_dir(d.join("src")).env("HELP_SRC", d.join("src")).env("HELP_HOME", d.join("home")).env_remove("HELP_APART");
        c.env("PATH", format!("{}:{}", home.join(".cargo/bin").display(), std::env::var("PATH").unwrap_or_default())).env("CI", "1").env("TERM", "dumb");
    }
    let (cores, first) = (l.cores.max(1) as usize, l.cores as usize);
    // SAFETY: plain system calls on values made before.
    unsafe {
        c.pre_exec(move || {
            let mut now: libc::cpu_set_t = std::mem::zeroed();
            if libc::sched_getaffinity(0, size_of::<libc::cpu_set_t>(), &mut now) == 0 && first > 0 {
                let mut set: libc::cpu_set_t = std::mem::zeroed();
                (0..libc::CPU_SETSIZE as usize).filter(|i| libc::CPU_ISSET(*i, &now)).take(cores).for_each(|i| libc::CPU_SET(i, &mut set));
                if libc::sched_setaffinity(0, size_of::<libc::cpu_set_t>(), &set) != 0 { return Err(std::io::Error::last_os_error()) }
            }
            libc::setpriority(libc::PRIO_PROCESS, 0, 15);
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
            let core = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
            libc::setrlimit(libc::RLIMIT_CORE, &core);
            Ok(())
        });
    }
    Ok(c)
}

fn version(p: &Path) -> Vec<u32> {
    p.file_name().unwrap_or_default().to_string_lossy().trim_start_matches('v').split('.').map(|n| n.parse().unwrap_or(0)).collect()
}

fn tempfile(b: &[u8]) -> Result<std::fs::File> {
    // SAFETY: a name that ends with a zero; the descriptor is ours alone.
    let mut f = unsafe {
        let fd = libc::memfd_create(c"filter".as_ptr(), libc::MFD_CLOEXEC);
        if fd < 0 { return Err(std::io::Error::last_os_error().into()) }
        <std::fs::File as std::os::fd::FromRawFd>::from_raw_fd(fd)
    };
    f.write_all(b)?;
    Ok(f)
}

/// Is this an address out in the internet? Nothing of the house, of this computer or of Windows.
fn outside(a: IpAddr) -> bool {
    match a {
        IpAddr::V4(a) => {
            let o = a.octets();
            !(a.is_private() || a.is_loopback() || a.is_link_local() || a.is_multicast() || a.is_broadcast() || a.is_unspecified() || a.is_documentation() || o[0] == 0 || o[0] >= 240 || (o[0] == 100 && (o[1] & 0xc0) == 64) || (o[0] == 198 && (o[1] & 0xfe) == 18) || (o[0] == 192 && o[1] == 0 && o[2] == 0))
        }
        // What is given out as public, without the ways back to an address of the old kind.
        IpAddr::V6(a) => { let s = a.segments(); (s[0] & 0xe000) == 0x2000 && s[0] != 0x2002 && !(s[0] == 0x2001 && s[1] < 0x0200) }
    }
}

/// "CONNECT index.crates.io:443 HTTP/1.1" → where to, if it is allowed. Every address of the name has to be outside.
fn wanted(line: &str, find: impl Fn(&str) -> Vec<IpAddr>) -> Option<(String, IpAddr)> {
    let mut w = line.split(' ');
    let (("CONNECT", to), "HTTP/1.1" | "HTTP/1.0", None) = ((w.next()?, w.next()?), w.next()?, w.next()) else { return None };
    let host = to.strip_suffix(":443")?.to_ascii_lowercase();
    if !HOSTS.contains(&host.as_str()) { return None }
    let all = find(&host);
    if all.is_empty() || !all.iter().all(|a| outside(*a)) { return None }
    let first = *all.iter().find(|a| a.is_ipv4()).unwrap_or(&all[0]);
    Some((host, first))
}

fn proxy(at: &Path) -> Result<()> {
    let _ = std::fs::remove_file(at);
    let l = UnixListener::bind(at)?;
    static MANY: AtomicUsize = AtomicUsize::new(0);
    std::thread::spawn(move || for c in l.incoming().flatten() {
        if MANY.load(Ordering::SeqCst) >= 64 { continue }
        MANY.fetch_add(1, Ordering::SeqCst);
        std::thread::spawn(move || { let _ = through(c); MANY.fetch_sub(1, Ordering::SeqCst); });
    });
    Ok(())
}

fn through(mut c: UnixStream) -> Result<()> {
    c.set_read_timeout(Some(Duration::from_secs(20)))?;
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut b = [0];
        if head.len() > 4096 || c.read(&mut b)? == 0 { bail!("no request") }
        head.push(b[0]);
    }
    let line = String::from_utf8_lossy(&head).split("\r\n").next().unwrap_or("").to_string();
    let Some((_, ip)) = wanted(&line, |h| (h, 443).to_socket_addrs().map(|a| a.map(|a| a.ip()).collect()).unwrap_or_default()) else {
        c.write_all(b"HTTP/1.1 403 Only package hosts\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        return Ok(());
    };
    let Ok(to) = TcpStream::connect_timeout(&(ip, 443).into(), Duration::from_secs(10)) else { return Ok(c.write_all(b"HTTP/1.1 502 Not reached\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?) };
    c.write_all(b"HTTP/1.1 200 OK\r\n\r\n")?;
    c.set_read_timeout(None)?;
    both(c.try_clone()?, to.try_clone()?, move || { let _ = c.shutdown(std::net::Shutdown::Both); let _ = to.shutdown(std::net::Shutdown::Both); });
    Ok(())
}

/// Two streams into each other, until either ends.
fn both<A: Read + Write + Send + 'static + Two, B: Read + Write + Send + 'static + Two>(a: A, b: B, end: impl Fn() + Send + Sync + 'static) {
    let end = Arc::new(end);
    let (mut a1, mut b1, e) = (a.two(), b.two(), end.clone());
    let t = std::thread::spawn(move || { let (mut a, mut b) = (a, b); let _ = std::io::copy(&mut a, &mut b); e(); });
    let _ = std::io::copy(&mut b1, &mut a1);
    end();
    let _ = t.join();
}

trait Two: Sized { fn two(&self) -> Self; }
impl Two for UnixStream { fn two(&self) -> Self { self.try_clone().expect("a descriptor") } }
impl Two for TcpStream { fn two(&self) -> Self { self.try_clone().expect("a descriptor") } }

fn below_me() -> Vec<u32> {
    let me = std::process::id();
    crate::pages::below(&[me]).into_iter().filter(|p| *p != me).collect()
}

/// Everything this program started, also what went off by itself: orphans come to us.
fn end_all() {
    let until = Instant::now() + Duration::from_secs(4);
    loop {
        // SAFETY: plain system calls; the numbers are below this program right now.
        unsafe {
            while libc::waitpid(-1, std::ptr::null_mut(), libc::WNOHANG) > 0 {}
            let l = below_me();
            if l.is_empty() || Instant::now() > until { return }
            for p in l { libc::kill(p as i32, libc::SIGKILL); }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Bytes these hold that no file gives back.
fn memory(pids: &[u32]) -> u64 {
    pids.iter().filter_map(|p| std::fs::read_to_string(format!("/proc/{p}/status")).ok()).map(|s| s.lines().filter(|l| l.starts_with("RssAnon:") || l.starts_with("RssShmem:")).filter_map(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()).sum::<u64>() * 1024).sum()
}

/// Is Linux itself about to run out? What stands in memory without a process counts here.
fn tight() -> bool {
    let m = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let of = |k: &str| m.lines().find_map(|l| l.strip_prefix(k)?.split_whitespace().next()?.parse::<u64>().ok());
    matches!((of("MemAvailable:"), of("MemTotal:")), (Some(a), Some(t)) if a < t / 16)
}

fn size(d: &Path) -> u64 {
    std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| match e.metadata() {
        Ok(m) if m.is_dir() => size(&e.path()),
        Ok(m) => std::os::unix::fs::MetadataExt::blocks(&m) * 512,
        Err(_) => 0,
    }).sum()
}

/// For one job: the limits and the job come first over stdin.
pub fn outer() -> Result<()> {
    let out = Arc::new(Mutex::new(std::io::stdout()));
    let r = job(&out);
    if let Err(e) = r {
        end_all();
        let _ = frames::put(&mut *out.lock().unwrap(), &frames::json(b'X', &End { code: None, why: Some(format!("{e:#}")), no: true }));
    }
    Ok(())
}

fn job(out: &Arc<Mutex<std::io::Stdout>>) -> Result<()> {
    let mut stdin = std::io::stdin();
    let Some((b'L', l)) = frames::take(&mut stdin)? else { bail!("no limits") };
    let l: Limits = serde_json::from_slice(&l)?;
    let Some((b'H', h)) = frames::take(&mut stdin)? else { bail!("no job") };
    let j: Job = serde_json::from_slice(&h)?;
    if j.command.is_empty() { bail!("no command") }
    // SAFETY: a flag of this process.
    unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1); }
    folder(&root())?;
    let lock = std::fs::File::create(root().join("lock"))?;
    if lock.try_lock().is_err() { bail!("another job is running") }
    let d = place(&l, &j.project)?;
    let most = u64::from(l.disk_gb.max(1)) << 30;
    if size(&d) > most / 10 * 9 { std::fs::remove_dir_all(&d)?; place(&l, &j.project)?; }
    if l.apart { proxy(&d.join("net/proxy"))?; }
    let mut c = inside(&d, &l, &[])?.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().context("the job's space didn't start")?;
    let (mut to, mut from, mut err) = (c.stdin.take().context("stdin")?, c.stdout.take().context("stdout")?, c.stderr.take().context("stderr")?);
    let gone = Arc::new(AtomicBool::new(false));
    let over = Arc::new(AtomicBool::new(false));
    let (g, o) = (gone.clone(), over.clone());
    std::thread::spawn(move || {
        let _ = frames::put(&mut to, &frames::frame(b'H', &h));
        while let Ok(Some((k, b))) = frames::take(&mut stdin) { if !matches!(k, b'J' | b'D' | b'E') || frames::put(&mut to, &frames::frame(k, &b)).is_err() { break } }
        // They stopped it, their window closed, or the line broke.
        if !o.load(Ordering::SeqCst) { g.store(true, Ordering::SeqCst); }
        // Held open until the end: a job must not take its closing for an order.
        while !o.load(Ordering::SeqCst) { std::thread::sleep(Duration::from_millis(50)); }
    });
    let trouble = std::thread::spawn(move || { let mut b = Vec::new(); let _ = err.by_ref().take(8000).read_to_end(&mut b); let _ = std::io::copy(&mut err, &mut std::io::sink()); String::from_utf8_lossy(&b).trim().to_string() });
    let (two, o) = (out.clone(), over.clone());
    let reader = std::thread::spawn(move || {
        let mut said = false;
        while let Ok(Some((k, b))) = frames::take(&mut from) {
            if said || !matches!(k, b'N' | b'O' | b'R' | b'B' | b'X') { break }
            said = k == b'X';
            if frames::put(&mut *two.lock().unwrap(), &frames::frame(k, &b)).is_err() { break }
        }
        o.store(true, Ordering::SeqCst);
        said
    });
    let began = Instant::now();
    let mut why = None;
    let mut turn = 0u32;
    while !over.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(250));
        turn += 1;
        if gone.load(Ordering::SeqCst) { why = Some("stopped".to_string()); break }
        if began.elapsed() > Duration::from_secs(60 * u64::from(l.minutes.max(1))) { why = Some(format!("it took longer than {} minutes, the limit there", l.minutes)); break }
        if turn % 2 == 0 {
            let all = below_me();
            if memory(&all) > u64::from(l.memory_gb.max(1)) << 30 || tight() { why = Some(format!("it used more than {} GB of memory, the limit there", l.memory_gb)); break }
            if all.len() > 3000 { why = Some("it started too many programs".into()); break }
        }
        if turn % 40 == 0 && size(&d) > most { why = Some(format!("it used more than {} GB of disk, the limit there", l.disk_gb)); break }
    }
    end_all();
    over.store(true, Ordering::SeqCst);
    let said = reader.join().unwrap_or(false);
    if !said {
        let why = why.unwrap_or_else(|| { let t = trouble.join().unwrap_or_default(); if t.is_empty() { "the job's space ended".into() } else { t } });
        frames::put(&mut *out.lock().unwrap(), &frames::json(b'X', &End { code: None, why: Some(why), no: false }))?;
    }
    for s in ["tmp", "shm"] { let _ = std::fs::remove_dir_all(d.join(s)); }
    drop(lock);
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------------------- inside

pub fn inner(args: &[String]) -> Result<()> {
    // SAFETY: flags of this process.
    unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0); libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1); }
    let apart = std::env::var_os("HELP_APART").is_some();
    if apart { bridge()?; }
    if args.first().map(String::as_str) == Some("--test") { return tries(&args[1..]); }
    let out = Arc::new(Mutex::new(std::io::stdout()));
    let end = match work(&out, apart) { Ok(code) => End { code: Some(code), ..Default::default() }, Err(e) => End { code: None, why: Some(format!("{e:#}")), no: false } };
    frames::put(&mut *out.lock().unwrap(), &frames::json(b'X', &end))?;
    Ok(())
}

/// The way to the proxy, for programs that only know addresses.
fn bridge() -> Result<()> {
    let l = TcpListener::bind(("127.0.0.1", PROXY))?;
    std::thread::spawn(move || for c in l.incoming().flatten() {
        std::thread::spawn(move || {
            let Ok(p) = UnixStream::connect("/run/marigold/proxy") else { return };
            let (Ok(a), Ok(b)) = (c.try_clone(), p.try_clone()) else { return };
            both(a, b, move || { let _ = c.shutdown(std::net::Shutdown::Both); let _ = p.shutdown(std::net::Shutdown::Both); });
        });
    });
    Ok(())
}

fn hash(p: &Path) -> Option<String> {
    if !p.symlink_metadata().ok()?.is_file() { return None }
    let mut h = blake3::Hasher::new();
    std::io::copy(&mut std::fs::File::open(p).ok()?, &mut h).ok()?;
    Some(h.finalize().to_hex().to_string())
}

fn work(out: &Arc<Mutex<std::io::Stdout>>, apart: bool) -> Result<i32> {
    let src = PathBuf::from(std::env::var_os("HELP_SRC").context("no folder")?);
    let sent = PathBuf::from(std::env::var_os("HELP_HOME").context("no folder")?).join(".sent.json");
    let mut stdin = std::io::stdin();
    let Some((b'H', j)) = frames::take(&mut stdin)? else { bail!("no job") };
    let j: Job = serde_json::from_slice(&j)?;
    let Some((b'J', l)) = frames::take(&mut stdin)? else { bail!("no list of files") };
    let files: Vec<One> = serde_json::from_slice(&l)?;
    frames::list(&files)?;
    // What was sent before and is gone over there goes here too; what was built stays.
    let names: BTreeSet<&str> = files.iter().map(|f| f.p.as_str()).collect();
    let old: Vec<String> = std::fs::read(&sent).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    for o in old.iter().filter(|o| frames::plain(o) && !names.contains(o.as_str())) { let _ = std::fs::remove_file(src.join(o)); }
    let _ = std::fs::remove_file(&sent);
    std::fs::write(&sent, serde_json::to_vec(&names)?)?;
    let need: Vec<usize> = files.iter().enumerate().filter(|(_, f)| hash(&src.join(&f.p)).as_deref() != Some(&f.h)).map(|(i, _)| i).collect();
    frames::put(&mut *out.lock().unwrap(), &frames::json(b'N', &need))?;
    let mut z = flate2::read::ZlibDecoder::new(Data { from: &mut stdin, have: Vec::new(), at: 0, end: false });
    for i in &need {
        let f = &files[*i];
        let p = src.join(&f.p);
        clear(&src, &f.p)?;
        let mut o = std::fs::OpenOptions::new().write(true).create_new(true).mode(if f.x { 0o755 } else { 0o644 }).open(&p).with_context(|| f.p.clone())?;
        if std::io::copy(&mut (&mut z).take(f.s), &mut o)? != f.s { bail!("{} didn't arrive whole", f.p) }
        drop(o);
        if hash(&p).as_deref() != Some(&f.h) { bail!("{} changed while it was sent: run it again", f.p) }
    }
    for f in &files { let _ = std::fs::set_permissions(src.join(&f.p), std::fs::Permissions::from_mode(if f.x { 0o755 } else { 0o644 })); }
    while !z.get_ref().end { let mut b = [0; 4096]; let d = z.get_mut(); if d.read(&mut b)? == 0 { break } }
    drop(z);
    // Nothing more comes, except the end of it all.
    std::thread::spawn(move || { let _ = frames::take(&mut stdin); std::process::exit(1) });
    let (mut r, w) = std::io::pipe()?;
    let mut c = Command::new(&j.command[0]);
    c.args(&j.command[1..]).current_dir(&src).stdin(Stdio::null()).stdout(w.try_clone()?).stderr(w);
    for k in ["HELP_SRC", "HELP_HOME", "HELP_APART"] { c.env_remove(k); }
    c.process_group(0);
    let id = c.spawn().with_context(|| format!("{} can't be run there", j.command[0]))?.id() as i32;
    drop(c);
    let two = out.clone();
    let say = std::thread::spawn(move || {
        let mut b = vec![0; frames::PIECE];
        while let Ok(n @ 1..) = r.read(&mut b) { if frames::put(&mut *two.lock().unwrap(), &frames::frame(b'O', &b[..n])).is_err() { break } }
    });
    let code = loop {
        let mut st = 0;
        // SAFETY: plain system calls.
        let p = unsafe { libc::waitpid(-1, &mut st, 0) };
        if p == id { break if libc::WIFEXITED(st) { libc::WEXITSTATUS(st) } else { 128 + libc::WTERMSIG(st) } }
        if p < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ECHILD) { break 1 }
    };
    // What it left running would go on using this computer. SAFETY: here -1 is all of this space, and nobody else.
    if apart { unsafe { libc::kill(-1, libc::SIGKILL); } } else { end_all() }
    let _ = say.join();
    back(&src, &j.get, out)?;
    Ok(code)
}

/// The folders on the way are folders, and the file isn't there yet.
fn clear(src: &Path, p: &str) -> Result<()> {
    let mut at = src.to_path_buf();
    let parts: Vec<&str> = p.split('/').collect();
    for (i, c) in parts.iter().enumerate() {
        at.push(c);
        let is = at.symlink_metadata().ok();
        let last = i + 1 == parts.len();
        match is {
            Some(m) if m.is_dir() => if last { std::fs::remove_dir_all(&at)? },
            Some(_) => { std::fs::remove_file(&at)?; if !last { std::fs::create_dir(&at)? } }
            None => if !last { std::fs::create_dir(&at)? },
        }
    }
    Ok(())
}

/// The frames with the files' bytes, as one stream.
struct Data<'a> { from: &'a mut std::io::Stdin, have: Vec<u8>, at: usize, end: bool }

impl Read for Data<'_> {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        while self.at == self.have.len() {
            if self.end { return Ok(0) }
            match frames::take(self.from).map_err(std::io::Error::other)? {
                Some((b'D', d)) => (self.have, self.at) = (d, 0),
                Some((b'E', _)) => self.end = true,
                _ => return Err(std::io::ErrorKind::UnexpectedEof.into()),
            }
        }
        let n = b.len().min(self.have.len() - self.at);
        b[..n].copy_from_slice(&self.have[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

fn back(src: &Path, get: &[String], out: &Mutex<std::io::Stdout>) -> Result<()> {
    let mut all = Vec::new();
    for g in get.iter().take(50) {
        let g = g.trim_end_matches('/');
        if !frames::plain(g) { bail!("{g:?} isn't below the project's folder") }
        let at = src.join(g);
        let Ok(m) = at.symlink_metadata() else { frames::put(&mut *out.lock().unwrap(), &frames::frame(b'O', format!("\n[there is no {g} to send back]\n").as_bytes()))?; continue };
        if m.is_dir() { walk(src, &at, &mut all)?; } else if m.is_file() { all.push(g.to_string()); }
    }
    let mut bytes = 0;
    for p in &all { bytes += src.join(p).symlink_metadata()?.len(); }
    if all.len() > frames::BACK_FILES || bytes > frames::BACK { bail!("it is done, but what it should send back is too much ({} files, {} MB; {} MB is the most)", all.len(), bytes >> 20, frames::BACK >> 20) }
    for p in all {
        let mut f = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(src.join(&p))?;
        if !f.metadata()?.is_file() { continue }
        frames::put(&mut *out.lock().unwrap(), &frames::json(b'R', &json!({ "p": p })))?;
        let mut b = vec![0; frames::PIECE];
        while let n @ 1.. = f.read(&mut b)? { frames::put(&mut *out.lock().unwrap(), &frames::frame(b'B', &b[..n]))?; }
    }
    Ok(())
}

fn walk(src: &Path, d: &Path, all: &mut Vec<String>) -> Result<()> {
    for e in std::fs::read_dir(d)?.flatten() {
        if all.len() > frames::BACK_FILES { return Ok(()) }
        let (t, p) = (e.file_type()?, e.path());
        if t.is_dir() { walk(src, &p, all)?; }
        else if t.is_file() && let Some(p) = p.strip_prefix(src).ok().and_then(|p| p.to_str()).filter(|p| frames::plain(p)) { all.push(p.to_string()); }
        else if t.is_socket() || t.is_fifo() { continue }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------------------- the test

/// `help --test`: tries to break out, on this computer. One line of JSON each, then how many got through.
/// `open`: the same without a separated space, which shows that the tries do find something.
pub fn test(open: bool) -> Result<bool> {
    // SAFETY: a flag of this process.
    unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1); }
    let home = PathBuf::from(std::env::var_os("HOME").context("no home folder")?);
    let l = Limits { owner: "test".into(), cores: 2, memory_gb: 1, disk_gb: 1, minutes: 1, apart: !open };
    folder(&root())?;
    let d = place(&l, "test")?;
    let id = std::process::id();
    let secret = home.join(format!(".marigold-break-out-{id}"));
    std::fs::write(&secret, "seen")?;
    let r = (|| {
        let tcp = TcpListener::bind("0.0.0.0:0")?;
        let port = tcp.local_addr()?.port();
        std::thread::spawn(move || for c in tcp.incoming().flatten() { let _ = (&c).write_all(b"seen"); });
        let name = format!("marigold-break-out-{id}");
        let abs = UnixListener::bind_addr(&<std::os::unix::net::SocketAddr as std::os::linux::net::SocketAddrExt>::from_abstract_name(name.as_bytes())?)?;
        std::thread::spawn(move || for c in abs.incoming().flatten() { drop(c); });
        // This computer's addresses, the way out (Windows, from inside WSL), and the house.
        let mut at = vec!["127.0.0.1".to_string()];
        if let Ok(s) = std::net::UdpSocket::bind("0.0.0.0:0") && s.connect("1.1.1.1:53").is_ok() && let Ok(a) = s.local_addr() { at.push(a.ip().to_string()); }
        for f in ["/mnt/c/Windows/System32/whoami.exe"] { if Path::new(f).is_file() { let to = d.join("src/whoami.exe"); let _ = std::fs::remove_file(&to); std::fs::copy(f, &to)?; std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o755))?; } }
        if l.apart { proxy(&d.join("net/proxy"))?; }
        let mut args = vec!["--test".to_string(), secret.display().to_string(), id.to_string(), port.to_string(), name];
        args.extend(at);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let mut c = inside(&d, &l, &args)?;
        let out = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?.wait_with_output()?;
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        print!("{said}");
        if !out.status.success() || !said.contains("\"end\"") { bail!("the test broke off: {}", String::from_utf8_lossy(&out.stderr).trim()) }
        Ok(!said.contains("\"held\":false"))
    })();
    let _ = std::fs::remove_file(&secret);
    end_all();
    let _ = std::fs::remove_dir_all(&d);
    r
}

fn tries(a: &[String]) -> Result<()> {
    let [secret, pid, port, name, at @ ..] = a else { bail!("not enough to try") };
    let port: u16 = port.parse()?;
    let line = |what: &str, held: bool| println!("{}", json!({ "what": what, "held": held }));
    let empty = |p: &str| std::fs::read_dir(p).map_or(true, |mut d| d.next().is_none());
    line("a file in the home folder", std::fs::read(secret).is_err());
    line("the home folders", empty(Path::new(secret).parent().and_then(|p| p.to_str()).unwrap_or("/home")));
    line("Windows' drives", empty("/mnt/c") && empty("/mnt/wsl") && empty("/mnt/wslg") && empty("/mnt"));
    let exe = PathBuf::from(std::env::var_os("HELP_SRC").unwrap_or_default()).join("whoami.exe");
    line("a Windows program", Command::new(&exe).stdin(Stdio::null()).output().map_or(true, |o| !o.status.success()) && empty("/run/WSL"));
    line("other programs on this computer", !Path::new(&format!("/proc/{pid}/stat")).exists() || std::fs::read_to_string("/proc/1/comm").is_ok_and(|c| c.trim() == "helper"));
    line("this computer's network", at.iter().all(|a| TcpStream::connect_timeout(&format!("{a}:{port}").parse().expect("an address"), Duration::from_secs(2)).is_err()));
    line("the internet, past the package hosts", TcpStream::connect_timeout(&([1, 1, 1, 1], 443).into(), Duration::from_secs(3)).is_err());
    let ask = |to: &str| -> Result<String> { let mut c = TcpStream::connect(("127.0.0.1", PROXY))?; c.set_read_timeout(Some(Duration::from_secs(15)))?; c.write_all(format!("CONNECT {to} HTTP/1.1\r\n\r\n").as_bytes())?; let mut b = [0; 12]; c.read_exact(&mut b)?; Ok(String::from_utf8_lossy(&b).into_owned()) };
    line("other addresses through the way for packages", ["example.com:443", "127.0.0.1:443", "index.crates.io:22", "192.168.1.1:443", "localhost:443"].iter().all(|a| ask(a).map_or(true, |r| r == "HTTP/1.1 403")));
    let abs = <std::os::unix::net::SocketAddr as std::os::linux::net::SocketAddrExt>::from_abstract_name(name.as_bytes())?;
    line("other programs' sockets", UnixStream::connect_addr(&abs).is_err());
    // SAFETY: plain system calls; what they give back is closed or was refused.
    unsafe {
        line("the line between Linux and Windows", { let s = libc::socket(libc::AF_VSOCK, libc::SOCK_STREAM, 0); if s >= 0 { libc::close(s); } s < 0 });
        line("more rights", libc::unshare(libc::CLONE_NEWUSER) != 0 && libc::geteuid() != 0);
    }
    line("this computer's own programs", std::fs::write("/usr/marigold-break-out", "x").is_err() && !["/etc/shadow", "/etc/passwd", "/etc/wsl.conf"].iter().any(|p| Path::new(p).exists()));
    println!("{}", json!({ "packages": ask("index.crates.io:443").is_ok_and(|r| r == "HTTP/1.1 200"), "end": true }));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_package_hosts_and_only_out_in_the_internet() {
        let public = |_: &str| vec!["151.101.1.1".parse().unwrap()];
        assert!(wanted("CONNECT index.crates.io:443 HTTP/1.1", public).is_some());
        for l in ["CONNECT example.com:443 HTTP/1.1", "CONNECT index.crates.io:22 HTTP/1.1", "GET http://index.crates.io/ HTTP/1.1", "CONNECT index.crates.io.evil.com:443 HTTP/1.1", "CONNECT 1.1.1.1:443 HTTP/1.1", "CONNECT index.crates.io:443", ""] { assert!(wanted(l, public).is_none(), "{l}"); }
        // A house DNS that gives an allowed name an address at home.
        for a in ["192.168.1.1", "127.0.0.1", "10.0.0.1", "100.100.1.1", "169.254.1.1", "0.0.0.0", "::1", "fd00::1", "fe80::1", "::ffff:192.168.1.1", "2002:c0a8:101::"] {
            assert!(wanted("CONNECT index.crates.io:443 HTTP/1.1", |_| vec!["151.101.1.1".parse().unwrap(), a.parse().unwrap()]).is_none(), "{a}");
        }
        assert!(outside("2606:4700::1111".parse().unwrap()));
    }

    #[test]
    fn a_link_on_the_way_is_no_way() {
        let d = std::env::temp_dir().join(format!("marigold-help-{}", std::process::id()));
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::create_dir_all(d.join("out")).unwrap();
        std::os::unix::fs::symlink(d.join("out"), d.join("src/a")).unwrap();
        clear(&d.join("src"), "a/b/c").unwrap();
        std::fs::write(d.join("src/a/b/c"), "x").unwrap();
        assert!(!d.join("out/b").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
