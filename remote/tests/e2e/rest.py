#!/usr/bin/env python3
"""The rest of what the plan promises, for real, over the internet: rest.py <marigold-remote> [guest program] [marigold]
The guard on a guest's turn, "go on and keep the question", later sessions, modes, limits, whole files, renamed private ones, the log."""
import os, sys
ME = os.path.dirname(os.path.abspath(__file__)); os.environ["MARIGOLD_KEEP_AFTER"] = "3"
src = open(ME + "/pages.py").read().split("g = None\ntry:")[0].replace('"LANG": "C.UTF-8"}', '"LANG": "C.UTF-8", "MARIGOLD_KEEP_AFTER": "3"}')
if len(sys.argv) > 3: src = src.replace('"PATH": f"{ME}/bin:', '"PATH": f"{ME}/bin:{os.path.dirname(os.path.abspath(sys.argv[3]))}:')
exec(src)
g = None
try:
    os.makedirs(f"{T}/p/a/proj2"); os.makedirs(f"{T}/p/a/late"); os.makedirs(f"{T}/p/b/hid")
    new = lambda n, d, i: sh("marigold", "new", n, d, "-d", "--", "claude", "--resume", f"{i}1111111-1111-1111-1111-111111111111")
    new("proj", f"{T}/p/a/proj", 1); new("proj2", f"{T}/p/a/proj2", 2); new("hid", f"{T}/p/b/hid", 3)
    open(T + "/p/a/proj/notes.txt", "w").write("all of the notes"); os.makedirs(H + "/.config/marigold", exist_ok=True)
    prefs = os.path.expanduser(H + "/.config/marigold/sessions.json"); time.sleep(1)
    P = {"session": {"name": "proj", "cwd": f"{T}/p/a/proj"}}
    s = ctl(do="give", of=P, can=["see", "write", "answer", "run", "files"])
    ctl(do="away", away="go"); s = ctl(do="on"); g = Guest(s["invite"], T + "/g/g.key"); g.until(line("wait"), "asked to wait", 40)
    ctl(do="allow", key=ctl(do="state")["state"]["waiting"][0], name="Sam"); g.until(line("on"), "on")
    pid = [x for x in json.loads(sh("marigold", "ls", "--json")) if x["name"] == "proj"][0]["pid"]
    import glob; turn = lambda: open(glob.glob(f"{T}/run/**/turn/{pid}-*", recursive=True)[0]).read()
    g.open("proj"); m = g.until(lambda v: v.get("mode"), "a mode")
    ok(m["mode"] == "manual", "the guest sees the mode")
    r = g.do("proj", {"mode": {"to": "edits"}}); ok("asks" in (r["error"] or "") or "ask before" in (r["error"] or ""), "not to a freer one than the owner set")
    r = g.do("proj", {"get": {"path": "notes.txt"}}); import base64
    ok(r["ok"]["name"] == "notes.txt" and base64.b64decode(r["ok"]["data"]) == b"all of the notes", "a whole file to keep")
    ok(g.do("proj", {"get": {"path": "../proj2/x"}})["error"] == "that file isn't shared", "and none from elsewhere")
    ok(g.do("proj", {"say": {"text": "hello"}})["error"] is None and turn().startswith("guest"), "their message makes it their turn")
    time.sleep(1); g.do("proj", {"say": {"text": "try ssh box"}})
    g.until(lambda v: "hook said" in text(v) and "deny" in text(v) and v, "the hook's no in the chat"); ok(True, "ssh in their turn: stopped by the session's own hook")
    has = lambda w: any(w in open(f).read() for f in glob.glob(f"{T}/home/.claude/projects/*/*.jsonl"))
    ok(g.do("proj", {"say": {"text": "idle", "now": True}})["error"] is None and not has("was told: now"), "at once, when it does nothing: just a message")
    time.sleep(1); g.do("proj", {"say": {"text": "work true"}}); time.sleep(1); r = g.do("proj", {"say": {"text": "hurry", "now": True}}); end = time.time() + 10
    while time.time() < end and not has("was told: now"): time.sleep(.2)
    ok(r["error"] is None and has("hurry") and has("was told: now"), "at once, while it works"); time.sleep(1.5)
    ok(g.do("proj", {"say": {"text": "", "now": True}})["error"] is None and g.do("proj", {"say": {"text": ""}})["error"] is None, "nothing to send is no mistake"); time.sleep(.5)
    stop = lambda t: (g.do("proj", {"say": {"text": t}}), time.sleep(1), g.do("proj", {"interrupt": {}}))[2]
    for t in ["this is too slow", "too slow:\n" + "\n".join(f"line {n}" for n in range(9))]:
        r = stop(t); b = (r["ok"] or {}).get("back") or {}; ok(r["error"] is None and b.get("text") == t and b["from"] is None, "stopped before it answered: their words come back to them, whole")
    png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="
    pic = g.do("proj", {"picture": {"data": png}})["ok"]; g.do("proj", {"say": {"text": "with a picture, too slow", "pics": [pic]}}); time.sleep(1); b = (g.do("proj", {"interrupt": {}})["ok"] or {}).get("back") or {}
    ok(b.get("text") == "with a picture, too slow", f"with a picture: the words, and no path: {b}")
    b = (stop("too slow " + "word " * 3000)["ok"] or {}).get("back") or {}; ok(7000 < len(b.get("text", "")) <= 8000 and ("too slow " + "word " * 3000).startswith(b["text"]), f"a very long one: its beginning, and nothing added: {len(b.get('text', ''))} {b.get('text', '')[:60]!r} … {b.get('text', '')[-60:]!r}")
    sh("marigold", "send", "proj", "the owner's own, too slow"); end = time.time() + 15
    while time.time() < end and not has("own, too slow"): time.sleep(.2)
    time.sleep(.5); r = g.do("proj", {"interrupt": {}}); ok(r["error"] is None and r["ok"] is None, "the owner's don't"); time.sleep(.5)
    g.do("proj", {"say": {"text": "alone"}}); end = time.time() + 15
    while time.time() < end and not has("alone"): time.sleep(.2)
    ok(has("alone") and not has("too slow[Marigold"), "and nothing of it stands before the next message")
    ask0 = g.do("proj", {"say": {"text": "ask run"}}); ok(ask0["error"] is None, "it asks for something only the owner may allow")
    g.until(lambda v: "later" in text(v) and "Marigold: the owner is away" in text(v) and v, "the answer for now", 30); k = ctl(do="state")["kept"]
    ok(len(k) == 1 and "rm notes.txt" in k[0]["what"] and os.path.exists(T + "/p/a/proj/notes.txt"), "said no for now, and kept for the owner")
    ok(any("got key 3" in l for l in g.all), "the No was pressed, not a yes"); ok(ctl(do="kept", at=k[0]["at"])["kept"] == [], "and done with")
    ok(turn().startswith("guest"), "still the guest's turn")
    P2 = {"session": {"name": "proj2", "cwd": f"{T}/p/a/proj2"}}; ctl(do="give", of=P2, can=["see"]); time.sleep(1.5)
    def wish(name, what): g.id += 1; g.say({"wish": {"id": g.id, "name": name, "what": what}}); return g.until(lambda v: v.get("done") and v["done"]["id"] == g.id and v["done"], "a wish")
    ok(wish("proj2", "write")["error"] is None and wish("proj2", "write")["error"] is None and ctl(do="state")["wishes"] == [{"name": "proj2", "what": "write", "no": False}], "they ask for more, twice: one question for the owner")
    ok(wish("hid", "see")["error"] == "that session isn't shared with you", "nothing is asked, or said, about one they don't see")
    ctl(do="wish_no", name="proj2", what="write"); wish("proj2", "write"); ok(ctl(do="state")["wishes"] == [], "a no stays a no")
    ctl(do="take", of=P2)
    ctl(do="limits", on=True); l = g.until(lambda v: v.get("list") and v["list"]["list"]["limits"] is not None and v["list"]["list"], "limits"); ok("claude" in l["limits"], "limits, when the owner shares them")
    ctl(do="full", hours=2); names = lambda want: g.until(lambda v: v.get("list") and sorted(r["name"] for r in v["list"]["list"]["rows"]) == want, f"the list {want}")
    names(["hid", "proj", "proj2"]); ok(True, "full control: every session")
    ctl(do="private", name="hid", on=True); names(["proj", "proj2"]); sh("marigold", "rename", "hid", "seen"); time.sleep(2)
    ctl(do="away", away="wait"); s = ctl(do="state"); ok("seen" in s["private"], "a private one stays private under another name")
    g.open("proj"); g.n += 1; g.say({"open": {"name": "seen", "n": g.n}}); c = g.until(lambda v: v.get("chat") and v["chat"]["n"] == g.n and v, "an answer"); ok("ready in" not in text(c), "and can't be opened by it")
    ctl(do="full", hours=0); names(["proj"]); ok(True, "full control ends")
    log = [f"{H}/.local/state/marigold/{f}" for f in os.listdir(f"{H}/.local/state/marigold") if f == "remote.log"][0]
    ok("kept for the owner" in open(log).read(), "all of it is in the log")
    os.rename(log, log + ".x"); os.mkdir(log); r = g.do("proj", {"say": {"text": "unseen"}}); ok("log" in (r["error"] or ""), "no log: nothing is done")
    print(f"\n{passed} checks passed")
finally:
    if g: g.end()
    sh(R, "off", ok=False); sh("marigold", "keeper", "stop", ok=False); time.sleep(0.5); shutil.rmtree(T, ignore_errors=True)
