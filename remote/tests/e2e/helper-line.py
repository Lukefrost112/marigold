#!/usr/bin/env python3
"""The line breaks in the middle of a job, without a word: helper-line.py <marigold-remote> [guest program] [marigold]
The owner's program is halted, so nothing comes from it any more; what runs on the guest's computer has to end by itself."""
import os, sys, signal
src = open(os.path.dirname(os.path.abspath(__file__)) + "/helper.py").read().split("g = None\ntry:")[0]; exec(src)
g = None; pid = None
try:
    W("a.txt", "one\n"); subprocess.run(["git", "init", "-q", P]); sh("marigold", "new", "proj", P, "-d", "--", "claude", "--resume", "11111111-1111-1111-1111-111111111111")
    s = ctl(do="on"); g = Guest(s["invite"], T + "/g/g.key"); g.until(line("wait"), "asked to wait", 40); ctl(do="allow", key=ctl(do="state")["state"]["waiting"][0], name="Sam"); g.until(line("on"), "on")
    ctl(do="lend", dir=P, on=True); lend("test"); lend({"on": {"hours": 8}}); lend({"project": {"name": "proj", "on": True}}); time.sleep(1.5)
    p = start("--", "sh", "-c", "echo up; setsid sleep 7201 & sleep 7201"); ok(p.stdout.readline() == "up\n" and alive("sleep 7201"), "it runs")
    pid = next(int(x) for x in subprocess.run(["pgrep", "-f", "marigold-remote serve"], capture_output=True, text=True).stdout.split() if f"HOME={H}".encode() in open(f"/proc/{x}/environ", "rb").read().split(b"\0"))
    os.kill(pid, signal.SIGSTOP); soon(lambda: not alive("sleep 7201"), "the line is silent: what ran there has ended", 60); g.until(line("off"), "and their window says so", 60)
    os.kill(pid, signal.SIGCONT); o, e = p.communicate(timeout=30); ok(p.returncode == 75, "the session is told: " + e.strip().splitlines()[-1]); g.until(line("on"), "back", 60); time.sleep(2); c, o, e = run("--", "cat", "a.txt"); ok(c == 0 and o == "one\n", "back by itself, and it runs again")
    print(f"\n{passed} checks passed")
finally:
    if pid:
        try: os.kill(pid, signal.SIGCONT)
        except ProcessLookupError: pass
    if g: g.end()
    sh(R, "off", ok=False); sh("marigold", "keeper", "stop", ok=False); time.sleep(0.5); shutil.rmtree(T, ignore_errors=True)
