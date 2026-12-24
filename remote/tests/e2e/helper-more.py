#!/usr/bin/env python3
"""The guest's computer as a helper, the rest: helper-more.py <marigold-remote> [guest program] [marigold]
Without a space of its own, links that point at the guest's files, and somebody else as the guest."""
import os, sys, signal
src = open(os.path.dirname(os.path.abspath(__file__)) + "/helper.py").read().split("g = None\ntry:")[0]; exec(src)
g = g2 = None; MINE = "the guest's own words"
def left(): return sorted(os.listdir(T))
try:
    W("a.txt", "one\n"); subprocess.run(["git", "init", "-q", P]); open(T + "/mine.txt", "w").write(MINE); sh("marigold", "new", "proj", P, "-d", "--", "claude", "--resume", "11111111-1111-1111-1111-111111111111"); time.sleep(1)
    s = ctl(do="on"); g = Guest(s["invite"], T + "/g/g.key"); g.until(line("wait"), "asked to wait", 40); ctl(do="allow", key=ctl(do="state")["state"]["waiting"][0], name="Sam"); g.until(line("on"), "on")
    ctl(do="give", of={"session": {"name": "proj", "cwd": P}}, can=["see"]); ctl(do="lend", dir=P, on=True); lend("test"); lend({"on": {"hours": 8}}); lend({"project": {"name": "proj", "on": True}}); time.sleep(1.5); there = left()
    run("--", "ln", "-s", T, "out"); c, o, e = run("--get", "out", "--", "true"); ok(c == 0 and "from Sam's computer: " not in e and MINE not in o + e, "a link to a folder of theirs brings nothing back")
    c, o, e = run("--get", "out/mine.txt", "--", "true"); ok(MINE not in o + e and not subprocess.run(["grep", "-rlF", MINE, H], capture_output=True).stdout, "nor a path through it")
    run("--", "sh", "-c", f"rm a.txt; ln -s {T}/mine.txt a.txt"); W("a.txt", MINE); c, o, e = run("--", "cat", "a.txt"); ok("sending 1 of" in e and o == MINE, "the same words behind a link don't count as here"); W("b/mine.txt", MINE); run("--", "sh", "-c", f"rm -rf b; ln -s {T} b"); c, o, e = run("--", "cat", "b/mine.txt"); ok("sending 1 of" in e and o == MINE, "nor behind a linked folder")
    ok(left() == there and open(T + "/mine.txt").read() == MINE, "and nothing of theirs changed")
    c, o, e = run("--help"); ok(c == 0 and "--only" in o and "sending" not in e, "--help is help, and no job"); c, o, e = run("--gt", "x", "--", "true"); ok(c not in (0, 75) and "no such option" in e, "nor is an option with a mistake in it")
    # A part of the project: that and nothing else goes over.
    W("part/in.txt", "in\n"); W("rest.txt", "rest\n"); c, o, e = run("--only", "part", "--", "sh", "-c", "find . -type f | grep -v '/[.]'"); ok(c == 0 and "./part/in.txt" in o and "rest.txt" not in o and "a.txt" not in o, "--only: just that part is there")
    refused(run("--only", "../", "--", "true"), "below the project", "not from outside it"); refused(run("--only", "nothing", "--", "true"), "no such file", "and a wrong name is said")
    # Without a space of its own: only said twice, and it starts switched off.
    ok("error" in lend({"apart": {"on": False, "sure": False}}), "not without a second yes"); r = lend({"apart": {"on": False, "sure": True}}); ok(r["lend"]["on"] is False, "it starts switched off"); refused(run("--", "true"), "doesn't help right now", "so nothing runs"); lend({"on": {"hours": 8}}); time.sleep(1.5)
    c, o, e = run("--get", "r.txt", "--", "sh", "-c", f"cat a.txt; cat {T}/mine.txt; echo r > r.txt; exit 6"); ok(c == 6 and o.count(MINE) == 2 and "1 file from Sam's computer" in e, "it runs, and there it can read what they can")
    p = start("--", "sh", "-c", "echo up; setsid sleep 7301 & setsid nohup sleep 7301 & sleep 7301"); ok(p.stdout.readline() == "up\n" and alive("sleep 7301"), "a long one"); lend({"stop": {}}); o, e = p.communicate(timeout=15); ok(p.returncode == 75, "Stop"); soon(lambda: not alive("sleep 7301"), "ends all of it, also what went off by itself")
    time.sleep(1); c, o, e = run("--", "sh", "-c", "setsid sleep 7302 & echo done"); ok(c == 0 and o == "done\n", "one that leaves something behind ends"); soon(lambda: not alive("sleep 7302"), "and what it left is gone")
    lend({"limits": {"cores": 2, "memory_gb": 1, "disk_gb": 1, "minutes": 5, "charging": True, "gaming": True}}); time.sleep(1); c, o, e = run("--", "sh", "-c", "nproc; python3 -c 'b=bytearray(1800<<20); import time; time.sleep(30)'"); ok(o == "2\n" and "1 GB of memory" in e, "the limits hold here too")
    p = start("--", "sh", "-c", "echo up; setsid sleep 7303 & sleep 7303"); p.stdout.readline(); g.p.kill(); soon(lambda: not alive("sleep 7303"), "their program dies: nothing goes on"); p.kill(); p.wait(); g.end(); g = None
    # Somebody else: what was said about the first one doesn't count for them.
    ctl(do="forget"); g2 = Guest(s["invite"], T + "/g/other.key"); g2.until(line("wait"), "somebody else waits", 60); ok(ctl(do="state")["lend"] == [], "sent away: what they could do is gone"); r = ctl(do="allow", key=ctl(do="state")["state"]["waiting"][0], name="Kim"); ok(r["lend"] == [] and r["shares"] == [], "somebody else is let in: they start with nothing"); g2.until(line("on"), "on"); g = g2; time.sleep(1); refused(run("--", "true"), "owner hasn't allowed", "and no job goes there")
    print(f"\n{passed} checks passed")
finally:
    if g: g.end()
    if g2 and g2 is not g: g2.end()
    sh(R, "off", ok=False); sh("marigold", "keeper", "stop", ok=False); time.sleep(0.5); shutil.rmtree(T, ignore_errors=True)
