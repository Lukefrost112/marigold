#!/usr/bin/env python3
"""The guest's computer runs a job of the owner's, for real, over the internet: helper.py <marigold-remote> [guest program] [marigold]
With jobs that misbehave. Needs bubblewrap, git and, for one check, cargo."""
import os, re, sys, signal
signal.signal(signal.SIGINT, signal.default_int_handler)  # started in the background of a script, Ctrl+C would mean nothing to what it starts
ME = os.path.dirname(os.path.abspath(__file__))
src = open(ME + "/pages.py").read().split("g = None\ntry:")[0]
if len(sys.argv) > 3: src = src.replace('"PATH": f"{ME}/bin:', '"PATH": f"{ME}/bin:{os.path.dirname(os.path.abspath(sys.argv[3]))}:')
exec(src)
P = f"{T}/p/a/proj"; W = lambda f, t: (os.makedirs(os.path.dirname(f"{P}/{f}") or P, exist_ok=True), open(f"{P}/{f}", "w").write(t))
last = None
def start(*a, cwd=P): return subprocess.Popen([R, "run", *a], env=env, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, stdin=subprocess.DEVNULL)
def run(*a, cwd=P, t=60):
    p = start(*a, cwd=cwd); o, e = p.communicate(timeout=t); global last; last = (p.returncode, o, e); return last
def lend(v, t=40): g.say({"lend": v}); return g.until(lambda x: "lend" in x and x, f"{v}", t)
def alive(mark): return subprocess.run(["pgrep", "-f", "^" + mark], capture_output=True).returncode == 0
def soon(f, what, t=12):
    end = time.time() + t
    while time.time() < end:
        if f(): return ok(True, what)
        time.sleep(0.2)
    ok(False, what)
def refused(r, words, what): ok(r[0] == 75 and words in r[2] and "Ask the person" in r[2], what if r[0] == 75 and words in r[2] else f"{what}: {r}")
def ok(is_, what):
    global passed
    if not is_: raise SystemExit(f"FAILED: {what}\n last run: {last}")
    passed += 1; print(f"{time.time() - T0:5.1f} ok", what, flush=True)
g = None
try:
    for d in [".cargo", ".rustup"]:
        real = os.path.expanduser(f"~/{d}")
        if os.path.isdir(real): (os.makedirs(f"{T}/.cargo", exist_ok=True), os.symlink(real + "/bin", f"{T}/.cargo/bin")) if d == ".cargo" else os.symlink(real, f"{T}/{d}")
    W("a.txt", "one\n"); W("src/b.txt", "two\n"); W(".env", "SECRET=1"); W("go.sh", "#!/bin/sh\necho ran\n"); os.chmod(P + "/go.sh", 0o755); subprocess.run(["git", "init", "-q", P])
    open(T + "/mine.txt", "w").write("the guest's own")
    refused(run("--", "true"), "sharing is off", "sharing off: not run, and not run here instead")
    sh("marigold", "new", "proj", P, "-d", "--", "claude", "--resume", "11111111-1111-1111-1111-111111111111"); time.sleep(1)
    s = ctl(do="on"); refused(run("--", "true"), "no guest", "no guest: not run"); g = Guest(s["invite"], T + "/g/g.key"); g.until(line("wait"), "asked to wait", 40)
    ctl(do="allow", key=ctl(do="state")["state"]["waiting"][0], name="Sam"); g.until(line("on"), "on"); time.sleep(1)
    s = ctl(do="state"); ok(P in s["tops"] and s["lend"] == [] and s["state"]["helper"]["on"] is False, "the owner sees that it is off")
    f = json.loads(sh(R, "files", P)); ok(sorted(f["files"]) == ["a.txt", "go.sh", "src/b.txt"] and f["stay"] == [".env"], "and which files would go, before a yes")
    refused(run("--", "true"), "owner hasn't allowed", "not without the owner's yes"); ctl(do="lend", dir=P, on=True)
    refused(run("--", "true"), "doesn't help right now", "not while it is off there")
    ok("error" in lend({"on": {"hours": None}}), "can't be switched on before the test"); r = lend("test"); ok(r["lend"] and r["lend"]["held"], f"the break-out test holds ({len(r['lend']['tries'])} tries)")
    ok(lend({"on": {"hours": 8}})["lend"]["on"], "on for tonight"); time.sleep(1.5)
    refused(run("--", "true"), "haven't said yes", "not without the guest's yes"); ok(lend("state")["lend"]["asked"] == ["proj"], "who is asked in their window"); lend({"project": {"name": "proj", "on": True}}); time.sleep(1.5)
    c, o, e = run("--", "sh", "-c", "cat a.txt src/b.txt; ./go.sh; ls -A; echo bad >&2; exit 3"); ok(c == 3 and o.startswith("one\ntwo\nran\n") and "bad" in o and ".env" not in o and ".env" in e, "it runs there: output and code are the command's, and the secret stayed")
    os.remove(P + "/src/b.txt"); W("a.txt", "new\n"); c, o, e = run("--", "sh", "-c", "cat a.txt; ls src; echo built > built.txt"); ok(c == 0 and o == "new\n" and "1 of 2" in e, "only what changed is sent, and what is gone goes")
    c, o, e = run("--get", "out", "--get", "none", "--", "sh", "-c", "cat built.txt; mkdir -p out/x; echo r > out/x/r.sh; chmod 755 out/x/r.sh; ln -s /etc/hostname out/l; ln -s /proc/self/environ out/m"); d = (re.findall(r"computer: (/\S+)\. They", e) or ["?"])[0]
    ok(c == 0 and o.startswith("built\n") and "no none" in o and "everything already" in e and os.path.isfile(d + "/out/x/r.sh") and oct(os.stat(d + "/out/x/r.sh").st_mode)[-3:] == "600" and sorted(os.listdir(d + "/out")) == ["x"], "what was built is kept; a result comes back into a folder of its own, not to be run, without the links")
    ok(run("--get", "../x", "--", "true")[0] == 75, "nothing from outside the folder")
    # A job that lays links where the next one's files go, and in the place of its folders.
    run("--", "sh", "-c", f"rm -rf a.txt src; ln -s {T}/mine.txt a.txt; ln -s {T} src; rm -rf /work/home/.cargo; ln -s {T} /work/home/.cargo; rmdir /tmp; ln -s {T} /work/src/tmp"); W("a.txt", "again\n"); W("src/mine.txt", "taken\n")
    c, o, e = run("--", "sh", "-c", f"cat a.txt src/mine.txt; cat {T}/mine.txt; ls {T}"); ok(o.startswith("again\ntaken\n") and "No such file" in o and open(T + "/mine.txt").read() == "the guest's own", "links laid by an earlier job lead nowhere"); run("--", "rm", "/work/home/.cargo", "tmp")
    ok("nodename" not in (o := run("--", "sh", "-c", "curl -sS -m 4 https://example.com; curl -sS -m 4 --noproxy '*' http://1.1.1.1; id -u; cat /proc/net/route")[1]) and "403" in o, "no internet but packages")
    p = start("--", "sh", "-c", "echo up; setsid sleep 7001 & sleep 7002"); ok(p.stdout.readline() == "up\n" and alive("sleep 7001"), "a long one runs, with its output live"); l = lend("state")["lend"]; ok(l["runs"]["command"].endswith("sleep 7002") and "up" in l["runs"]["out"], "they see what runs, and its output")
    refused(run("--", "true"), "busy", "one at a time"); lend({"stop": {}}); o, e = p.communicate(timeout=15); ok(p.returncode == 75 and "they stopped it" in e, "their Stop ends it, and says so"); soon(lambda: not alive("sleep 700"), "also what went off by itself")
    time.sleep(1); p = start("--", "sh", "-c", "echo up; sleep 7003"); p.stdout.readline(); p.send_signal(signal.SIGINT); p.wait(); soon(lambda: not alive("sleep 7003"), "stopped in the session: stopped there")
    time.sleep(1); open(T + "/g/game", "w"); refused(run("--", "true"), "full screen", "not while they play"); os.remove(T + "/g/game"); p = start("--", "sh", "-c", "echo up; sleep 7004"); p.stdout.readline(); open(T + "/g/battery", "w"); o, e = p.communicate(timeout=15); ok(p.returncode == 75 and "battery" in e, "off the charger: it ends"); os.remove(T + "/g/battery"); soon(lambda: not alive("sleep 7004"), "and is gone")
    lend({"limits": {"cores": 2, "memory_gb": 1, "disk_gb": 1, "minutes": 5, "charging": True, "gaming": True}}); time.sleep(1)
    c, o, e = run("--", "sh", "-c", "nproc; python3 -c 'b=bytearray(1800<<20); import time; time.sleep(30)'"); ok(o == "2\n" and "1 GB of memory" in e, "two processors, and no more memory than they said")
    c, o, e = run("--", "sh", "-c", "fallocate -l 1500M big; sleep 40"); ok("GB of disk" in e, "and no more disk"); 
    W("Cargo.toml", '[package]\nname="t"\nversion="0.1.0"\nedition="2021"\n[dependencies]\nitoa="1"\n'); W("src/main.rs", 'fn main(){println!("{}", itoa::Buffer::new().format(42))}'); lend({"limits": {"cores": 4, "memory_gb": 4, "disk_gb": 5, "minutes": 5, "charging": True, "gaming": True}}); time.sleep(1)
    if os.path.isdir(T + "/.rustup"): c, o, e = run("--", "cargo", "run"); ok(c == 0 and "42" in o and "Compiling itoa" in o, "a real cargo build, with a package from the internet") if c == 0 else ok(False, o + e)
    p = start("--", "sh", "-c", "echo up; sleep 7005"); p.stdout.readline(); ctl(do="off"); o, e = p.communicate(timeout=20); ok(p.returncode == 75, "sharing off: it ends"); soon(lambda: not alive("sleep 7005"), "and is gone there", 40)
    ctl(do="on"); g.until(line("on"), "on again", 60); time.sleep(2); p = start("--", "sh", "-c", "echo up; setsid sleep 7006 & sleep 7007"); ok(p.stdout.readline() == "up\n", "on again, it runs again"); g.p.kill(); soon(lambda: not alive("sleep 700"), "their program dies: nothing goes on"); o, e = p.communicate(timeout=60); ok(p.returncode == 75, "and the session is told")
    log = open(f"{H}/.local/state/marigold/remote.log").read(); mine = open(T + "/g/helper/helper.log").read(); ok("on the guest's computer" in log and "sleep 7002" in mine and "stopped it" in mine, "both sides wrote it down")
    print(f"\n{passed} checks passed")
finally:
    if g: g.end()
    sh(R, "off", ok=False); sh("marigold", "keeper", "stop", ok=False); time.sleep(0.5); shutil.rmtree(T, ignore_errors=True)
