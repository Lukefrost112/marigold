#!/usr/bin/env python3
"""Both sides for real, over the internet, with made-up sessions on a keeper of their own: run.py <marigold-remote> [guest program]"""
import json, os, queue, shutil, subprocess, sys, tempfile, threading, time
ME = os.path.dirname(os.path.abspath(__file__)); R = os.path.abspath(sys.argv[1]); G = os.path.abspath(sys.argv[2]) if len(sys.argv) > 2 else R
T = tempfile.mkdtemp(prefix="mr-"); H = T + "/home"
for d in ["home", "run", "p/a/proj", "p/a/readonly", "p/a/hidden", "p/a/grouped"]: os.makedirs(f"{T}/{d}")
os.chmod(T + "/run", 0o700)
env = {"HOME": H, "XDG_RUNTIME_DIR": T + "/run", "XDG_CONFIG_HOME": H + "/.config", "XDG_STATE_HOME": H + "/.local/state", "MARIGOLD_SOCKET": T + "/run/k.sock", "PATH": f"{ME}/bin:{os.environ['HOME']}/.local/bin:/usr/bin:/bin", "TERM": "xterm-256color", "LANG": "C.UTF-8"}
def sh(*a, ok=True):
    r = subprocess.run(a, env=env, capture_output=True, text=True, stdin=subprocess.DEVNULL)
    if ok and r.returncode: raise SystemExit(f"{a}: {r.stderr or r.stdout}")
    return r.stdout
def ctl(**k): return json.loads(sh(R, "ctl", json.dumps(k)))
class Guest:
    def __init__(s, invite, key):
        s.p = subprocess.Popen([G, "guest", invite, key], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, env={"PATH": "/usr/bin", "HOME": T}); s.q = queue.Queue(); s.all = []; s.n = 0; s.id = 0
        threading.Thread(target=lambda: [s.q.put(l) for l in s.p.stdout], daemon=True).start()
    def until(s, f, what, t=25):
        end = time.time() + t
        while time.time() < end:
            try: l = s.q.get(timeout=0.2)
            except queue.Empty: continue
            s.all.append(l)
            try: v = json.loads(l)
            except ValueError: v = {"text": l}
            r = f(v)
            if r: return r
        raise SystemExit(f"FAILED: {what}\n last: {s.all[-4:]}")
    def say(s, v): s.p.stdin.write(json.dumps(v) + "\n"); s.p.stdin.flush()
    def open(s, name):
        s.n += 1; s.say({"open": {"name": name, "n": s.n}})
        return s.until(lambda v: v.get("chat") and v["chat"]["n"] == s.n and v["chat"]["chat"], f"the chat of {name}")
    def do(s, name, what):
        s.id += 1; s.say({"do": {"id": s.id, "name": name, "what": what}})
        return s.until(lambda v: v.get("done") and v["done"]["id"] == s.id and v["done"], f"{what}")
    def end(s): s.p.kill(); s.p.wait()
passed, T0 = 0, time.time()
def ok(is_, what):
    global passed
    if not is_: raise SystemExit(f"FAILED: {what}")
    passed += 1; print(f"{time.time() - T0:5.1f} ok", what, flush=True)
line = lambda w: (lambda v: v.get("line") == w and v)
text = lambda c: json.dumps(c)
g = None
try:
    for i, n in enumerate(["proj", "readonly", "hidden", "grouped"], 1): sh("marigold", "new", n, f"{T}/p/a/{n}", "-d", "--", "claude", "--resume", f"{str(i) * 8}-1111-1111-1111-111111111111")
    open(T + "/p/a/proj/a.txt", "w").write("in the project"); open(T + "/p/a/proj/.env", "w").write("KEY"); time.sleep(1)
    of = lambda n: {"session": {"name": n, "cwd": f"{T}/p/a/{n}"}}
    s = ctl(do="state"); ok(not s["on"] and not s["state"]["online"] and all(not x["can"] for x in s["sessions"]) and len(s["sessions"]) == 4, "off, and nothing shared, from the start")
    ctl(do="give", of=of("proj"), can=["see", "write"]); ctl(do="give", of=of("readonly"), can=["see"])
    g = Guest(s["invite"], T + "/g.key"); g.until(line("off"), "says it when sharing is off"); passed += 1
    ctl(do="on"); w = g.until(line("wait"), "asked to wait", 40)["words"]
    st = ctl(do="state")["state"]; ok(st["waiting"][1] == w, f"the same four words on both sides: {w}")
    ok(not any('"list"' in l for l in g.all), "nothing is told before they are let in")
    ok("waiting any more" in subprocess.run([R, "ctl", json.dumps({"do": "allow", "key": "0" * 64, "name": "Sam"})], env=env, capture_output=True, text=True).stderr, "another key isn't let in")
    ctl(do="allow", key=st["waiting"][0], name="Sam"); g.until(line("on"), "on")
    rows = g.until(lambda v: v.get("list"), "the list") if not any('"list"' in l for l in g.all) else json.loads([l for l in g.all if '"list"' in l][-1])["list"]
    rows = rows["list"]["rows"]; ok(sorted(r["name"] for r in rows) == ["proj", "readonly"], "two sessions, and no trace of the others")
    c = g.open("proj"); ok("hello from the owner" in text(c) and "HIDDEN" not in text(c) and T not in text(c), "the words of the chat, no commands, no paths")
    t = time.time(); r = g.do("proj", {"say": {"text": "!cat @/etc/passwd"}}); ok(r["error"] is None, f"a message arrives ({time.time() - t:.1f} s)")
    g.until(lambda v: v.get("chat") and "got it" in text(v), "the answer"); ok('"from": null' in text(g.all[-1]).replace('\\"', '"') or "!cat @ /etc/passwd" in "".join(g.all), "their own message comes back as theirs")
    ok(all("can read" in (g.do("readonly", {"say": w})["error"] or "") for w in [{"text": "x"}, {"text": "x", "now": True}, {"text": "", "now": True}, {"text": ""}]), "read only is read only")
    a, b = g.do("hidden", {"say": {"text": "x"}})["error"], g.do("nothing", {"say": {"text": "x"}})["error"]; ok(a == b and "isn't shared" in a, "hidden and not there are one answer")
    g.n += 1; g.say({"open": {"name": "hidden", "n": g.n}}); c = g.until(lambda v: v.get("chat") and v["chat"]["n"] == g.n and v["chat"]["chat"], "hidden"); ok(not c["update"]["items"], "a hidden chat stays empty")
    ok("shared that" in g.do("proj", {"file": {"path": "a.txt"}})["error"], "files are not shared yet")
    g.open("proj"); g.do("proj", {"say": {"text": "ask run"}}); time.sleep(2.5)
    ok("isn't asking" in g.do("proj", {"answer": {"text": "Bash command\n\nrm notes.txt\nDelete the old notes\n\nDo you want to proceed?", "key": "1", "label": "Yes"}})["error"], "a permission can't be answered without the right to")
    ctl(do="give", of=of("proj"), can=["see", "write", "answer"]); time.sleep(1)
    ok("isn't asking" in g.do("proj", {"answer": {"text": "Bash command\n\nrm notes.txt\nDelete the old notes\n\nDo you want to proceed?", "key": "1", "label": "Yes"}})["error"], "nor with the right to answer questions")
    ctl(do="give", of=of("proj"), can=["see", "write", "answer", "approve", "files", "run"])
    q = g.until(lambda v: v.get("question") and v["question"]["question"], "the permission is shown"); ok([c["key"] for c in q["choices"]] == ["1", "3"], "yes once, or no")
    ok("owner has to choose" in g.do("proj", {"answer": {"text": q["text"], "key": "2", "label": "Yes, and don't ask again for rm commands"}})["error"], "never yes to everything after it")
    ok(g.do("proj", {"answer": {"text": q["text"], "key": "1", "label": "Yes"}})["error"] is None, "yes"); g.until(lambda v: v.get("chat") and "run got key" in text(v) and "run got key 3" not in text(v), "the key arrived"); passed += 1
    ctl(do="give", of=of("proj"), can=["see", "write", "answer", "files"])
    for what, key in [("colour", "2"), ("plan", "2")]:
        g.do("proj", {"say": {"text": "ask " + what}}); q = g.until(lambda v: v.get("question") and v["question"]["question"], what)
        ok(g.do("proj", {"answer": {"text": q["text"], "key": key, "label": next(c["label"] for c in q["choices"] if c["key"] == key)}})["error"] is None and "auto mode" not in text(q), f"{what}: answered"); g.until(lambda v: v.get("chat") and f"{what} got key {key}" in text(v), "arrived")
    ok(g.do("proj", {"file": {"path": "a.txt"}})["ok"]["text"] == "in the project", "a file of the project")
    for p in [".env", "../hidden/x", "/etc/passwd"]: ok(g.do("proj", {"file": {"path": p}})["error"] == "that file isn't shared", f"not {p}")
    png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="
    f = g.do("proj", {"picture": {"data": png}})["ok"]; ok(g.do("proj", {"say": {"text": "look", "pics": [f]}})["error"] is None, "a picture goes with a message")
    ok(g.do("proj", {"say": {"text": "look", "pics": ["../guest.json"]}})["error"] == "no such picture", "and only a picture"); ok(g.do("proj", {"picture": {"data": "aGVsbG8="}})["error"] == "not a picture", "checked by what is in it")
    ctl(do="private", name="proj", on=True); g.until(lambda v: v.get("list") and [r["name"] for r in v["list"]["list"]["rows"]] == ["readonly"], "private: gone at once"); passed += 1
    ok("isn't shared" in g.do("proj", {"say": {"text": "x"}})["error"], "and closed")
    ctl(do="full", hours=1); g.until(lambda v: v.get("list") and sorted(r["name"] for r in v["list"]["list"]["rows"]) == ["grouped", "hidden", "readonly"], "full control: all but the private one"); passed += 1
    ok("isn't shared" in g.do("proj", {"say": {"text": "x"}})["error"], "private beats full control"); ctl(do="full", hours=0)
    g2 = Guest(s["invite"], T + "/g2.key"); r = g2.until(lambda v: v.get("line") in ("off", "wait", "on") and v, "a stranger", 40); ok(r["line"] == "off", "a stranger with the invitation is turned away"); g2.end()
    t = time.time(); s = ctl(do="off"); g.until(line("off"), "cut off"); ok(time.time() - t < 3 and not s["on"], f"switched off: cut in {time.time() - t:.1f} s")
    time.sleep(0.5); ok(not ctl(do="state")["state"]["online"], "and the program has ended")
    g.say({"do": {"id": 999, "name": "readonly", "what": {"say": {"text": "LATER"}}}}); g.until(lambda v: "no connection" in v.get("text", ""), "said that it wasn't sent"); passed += 1
    ctl(do="private", name="proj", on=False); ctl(do="on"); g.until(line("on"), "comes back by itself, without words", 60); passed += 1
    # Off and at once on again: the program from before is still ending, and must not be taken for the one that goes on.
    for wait in (.45, .7, 1): ctl(do="off"); time.sleep(wait); ctl(do="on"); time.sleep(3); ok(subprocess.run(["pgrep", "-f", f"^{R} serve"], capture_output=True, text=True).stdout.split() and any(f"HOME={H}" in open(f"/proc/{p}/environ").read().split("\0") for p in subprocess.run(["pgrep", "-f", f"^{R} serve"], capture_output=True, text=True).stdout.split()), f"off and on again after {wait} s: it runs")
    g.until(line("on"), "and the guest is back", 60); passed += 1
    ok("LATER" not in "".join(g.all[-6:]), "nothing is sent later")
    ctl(do="forget"); g.until(lambda v: v.get("line") in ("off", "wait") and v, "sent away"); passed += 1
    print(f"\n{passed} checks passed")
finally:
    if g: g.end()
    subprocess.run([R, "ctl", '{"do":"off"}'], env=env, capture_output=True)
    for n in ["proj", "readonly", "hidden", "grouped"]: sh("marigold", "kill", n, ok=False)
    sh("marigold", "keeper", "stop", ok=False)
    log = H + "/.local/state/marigold/remote.log"
    if os.path.exists(log) and "-v" in sys.argv: print(open(log).read())
    time.sleep(0.5); shutil.rmtree(T, ignore_errors=True)
