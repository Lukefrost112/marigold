#!/usr/bin/env python3
"""Local pages of a session on the other computer, for real, over the internet (needs Plannotator): pages.py <marigold-remote> [guest program]"""
import json, os, queue, shutil, subprocess, sys, tempfile, threading, time
ME = os.path.dirname(os.path.abspath(__file__)); R = os.path.abspath(sys.argv[1]); G = os.path.abspath(sys.argv[2]) if len(sys.argv) > 2 else R
T = tempfile.mkdtemp(prefix="mr-"); H = T + "/home"
for d in ["home", "run", "p/a/proj"]: os.makedirs(f"{T}/{d}")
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
import http.client
def ask(url, method="GET", path="/", body=None, **h):
    port = int(url.split(":")[2].strip("/")); c = http.client.HTTPConnection("127.0.0.1", port, timeout=60)
    t = time.time(); c.request(method, path, body, {"Host": url.split("/")[2], **h}); r = c.getresponse(); return r.status, r.read(), time.time() - t
g = None
try:
    sh("marigold", "new", "proj", f"{T}/p/a/proj", "-d", "--", "claude", "--resume", "11111111-1111-1111-1111-111111111111")
    open(T + "/p/a/proj/index.html", "w").write("<title>x</title>the page of the project"); time.sleep(1)
    give = lambda *can: ctl(do="give", of={"session": {"name": "proj", "cwd": f"{T}/p/a/proj"}}, can=list(can))
    give("see", "write", "answer"); s = ctl(do="on"); g = Guest(s["invite"], T + "/g/g.key"); g.until(line("wait"), "asked to wait", 40)
    ctl(do="allow", key=ctl(do="state")["state"]["waiting"][0], name="Sam"); g.until(line("on"), "on")
    pages = lambda n, t=15: g.until(lambda v: v.get("list") and [p for r in v["list"]["list"]["rows"] for p in r["pages"]] == n or (v.get("list") and len(n) == 1 and n[0] is None and [p for r in v["list"]["list"]["rows"] for p in r["pages"]]), f"pages {n}", t)
    def url(port): g.say({"page": ["proj", port]}); return g.until(lambda v: v.get("url"), "an address")
    g.open("proj"); g.do("proj", {"say": {"text": "open plan"}}); p = pages([None])[0]; ok(p["plan"], "a plan that opens is offered as a page")
    u = url(p["port"])["Ok"]; ok(u.startswith("http://page.marigold.localhost:"), "it has an address here")
    st, b, took = ask(u); ok(st == 200 and b"<html" in b.lower(), f"the page comes ({took:.1f} s)")
    js = next(w for w in b.decode().split('"') if w.startswith("/assets/index-") and w.endswith(".js"))
    st, one, took = ask(u, path=js); ok(st == 200 and len(one) > 1_000_000, f"its big part, {len(one) / 1e6:.1f} MB, the first time ({took:.1f} s)")
    time.sleep(1); st, two, again = ask(u, path=js); ok(two == one and os.listdir(T + "/g/pages") and again < 0.15, f"and from here the next time ({again:.3f} s)")
    st, b, _ = ask(u, path="/api/plan"); session = json.loads(b)["serverSession"]; ok("Build the span" in b.decode(), "the plan itself")
    ok(all(ask(u, path=x)[0] == 404 for x in ["/api/doc?path=/etc/passwd", "/api/ai/capabilities", "/api/skills"]) and ask(u, "POST", "/api/config", "{}")[0] == 404, "nothing else of Plannotator")
    ok(ask(u, "POST", "/api/approve", "{}", Origin="http://evil.example")[0] == 403 and ask(u, Host="evil.example")[0] == 403, "another web site can't use the door")
    give("see", "write"); time.sleep(.5); ok(ask(u, path="/api/plan")[0] == 410, "without the right to answer it is closed at once"); give("see", "write", "answer", "pages"); pages([None])
    st, b, _ = ask(u, "POST", "/api/approve", json.dumps({"permissionMode": "bypassPermissions", "serverSession": session, "feedback": ""}), Origin=u.rstrip("/")); ok(st == 200, "approved from there")
    said = text(g.until(lambda v: "plannotator said" in text(v) and v, "the answer in the chat")); ok("allow" in said and "bypass" not in said and '\\"mode\\": \\"default' in said.replace('\\":\\"', '\\": \\"'), "a yes, and not to everything after it")
    pages([]); ok(ask(u)[0] == 410, "answered: the page is closed, and says so")
    g.do("proj", {"say": {"text": "serve"}}); p = pages([None])
    ok(len(p) == 1 and not p[0]["plan"], "the page of a background command is offered; another program's isn't"); u = url(p[0]["port"])["Ok"]
    ok(b"the page of the project" in ask(u)[1], "and opens")
    other = open(H + "/job.output.hidden").read().split("port ")[1].split(" ")[0]; ok(ask(url(int(other))["Ok"])[0] == 410, "a port that isn't offered stays shut")
    give("see", "write", "answer"); pages([]); ok(ask(u)[0] == 410, "that one needs its own right")
    # Sessions of their own, and one again.
    os.makedirs(H + "/.config/marigold", exist_ok=True); before = json.loads(sh("marigold", "ls", "--json")); before = before if isinstance(before, list) else before["sessions"]
    ok(g.do("proj", {"restart": {}})["error"] is not None, "starting it again needs its own right"); give("see", "write", "answer", "run")
    r = g.do("proj", {"restart": {}}); ok(r["error"] is None, f"started again {r['error'] or ''}")
    now_ = json.loads(sh("marigold", "ls", "--json")); now_ = now_ if isinstance(now_, list) else now_["sessions"]
    argv = lambda all_: next(x["argv"] for x in all_ if x["name"] == "proj"); ok(argv(now_)[:3] == ["claude", "--permission-mode", "default"] and "--resume" in argv(now_), f"in Manual, with its own conversation")
    def new(project, name): g.id += 1; g.say({"new": {"id": g.id, "project": project, "name": name}}); return g.until(lambda v: v.get("done") and v["done"]["id"] == g.id and v["done"], "a new session")
    ok(new("P", "x")["error"] is not None, "no new session where nothing was said")
    prefs = subprocess.run(["find", H, "-name", "*.json", "-path", "*marigold*"], capture_output=True, text=True).stdout.split()
    json.dump({"projects": [{"name": "P", "folder": T + "/p/a"}]}, open(H + "/.config/marigold/desk-sessions.json", "w"))
    ctl(do="give", of={"project": {"name": "P"}}, can=["see", "write"]); ok(new("P", "x")["error"] is not None, "nor where they may only write")
    ctl(do="new", project="P", on=True); r = new("P", "../The Arch!"); ok(r["ok"] == "sam-the-arch", f"a new one, with their name before it {r}")
    now_ = json.loads(sh("marigold", "ls", "--json")); now_ = now_ if isinstance(now_, list) else now_["sessions"]; n = next(x for x in now_ if x["name"] == "sam-the-arch"); ok(n["cwd"] == T + "/p/a" and n["argv"] == ["claude", "--permission-mode", "default"], "in the project's folder, in Manual")
    ctl(do="off"); g.until(line("off"), "off"); ok("Err" in url(p[0]["port"]) and ask(u)[0] == 410, "cut off: nothing opens")
    print(f"\n{passed} checks passed")
finally:
    if g: g.end()
    subprocess.run([R, "ctl", '{"do":"off"}'], env=env, capture_output=True)
    for n in ["proj", "sam-the-arch"]: sh("marigold", "kill", n, ok=False)
    sh("marigold", "keeper", "stop", ok=False)
    log = H + "/.local/state/marigold/remote.log"
    if os.path.exists(log) and "-v" in sys.argv: print(open(log).read())
    time.sleep(0.5); shutil.rmtree(T, ignore_errors=True)
