#!/usr/bin/env python3
"""The Windows program as a guest, against a made-up owner in WSL: window.py <marigold-remote> <marigold.exe> <folder for pictures>
The program runs off the screen, with a profile and a key of its own. Needs Node for Windows."""
import json, os, shutil, subprocess, sys, tempfile, time
ME = os.path.dirname(os.path.abspath(__file__)); R, EXE, SHOTS = map(os.path.abspath, sys.argv[1:4])
T = tempfile.mkdtemp(prefix="mr-"); H = T + "/home"; os.makedirs(SHOTS, exist_ok=True)
for d in ["home", "run", "p/a/proj", "p/a/readonly", "p/a/hidden"]: os.makedirs(f"{T}/{d}")
os.chmod(T + "/run", 0o700)
env = {"HOME": H, "XDG_RUNTIME_DIR": T + "/run", "XDG_CONFIG_HOME": H + "/.config", "XDG_STATE_HOME": H + "/.local/state", "MARIGOLD_SOCKET": T + "/run/k.sock", "PATH": f"{ME}/bin:{os.environ['HOME']}/.local/bin:/usr/bin:/bin", "TERM": "xterm-256color", "LANG": "C.UTF-8"}
def sh(*a, ok=True):
    r = subprocess.run(a, env=env, capture_output=True, text=True, stdin=subprocess.DEVNULL)
    if ok and r.returncode: raise SystemExit(f"{a}: {r.stderr or r.stdout}")
    return r.stdout
def ctl(**k): return json.loads(sh(R, "ctl", json.dumps(k)))
win = lambda p: subprocess.run(["wslpath", "-w", p], capture_output=True, text=True).stdout.strip()
of = lambda n: {"session": {"name": n, "cwd": f"{T}/p/a/{n}"}}
# A program on a network folder is asked about by Windows, so it runs from one of its own.
local = subprocess.run(["cmd.exe", "/c", "echo %TEMP%"], cwd="/mnt/c", capture_output=True, text=True).stdout.strip()
W = subprocess.run(["wslpath", "-u", local], capture_output=True, text=True).stdout.strip() + "/marigold-guest-test"
shutil.rmtree(W, ignore_errors=True); os.makedirs(W)
app = node = None
try:
    for f in [EXE, os.path.join(os.path.dirname(EXE), "WebView2Loader.dll"), ME + "/window.mjs"]: shutil.copy(f, W)
    shutil.copy(W + "/marigold.exe", W + "/marigold-guest-test.exe")
    subprocess.run([os.environ["HOME"] + "/.local/bin/marigold", "where"], stdout=open(W + "/place.json", "w"), check=True)
    for i, n in enumerate(["proj", "readonly", "hidden"], 1): sh("marigold", "new", n, f"{T}/p/a/{n}", "-d", "--", "claude", "--resume", f"{str(i) * 8}-1111-1111-1111-111111111111")
    open(T + "/p/a/proj/a.txt", "w").write("in the project"); time.sleep(1)
    ctl(do="give", of=of("proj"), can=["see", "write", "answer", "approve", "files", "run"]); ctl(do="give", of=of("readonly"), can=["see"]); s = ctl(do="on")
    e = {**os.environ, "MARIGOLD_TEST": "1", "MARIGOLD_GUEST_KEY": win(W) + "\\guest.key", "WEBVIEW2_USER_DATA_FOLDER": win(W) + "\\profile", "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": "--remote-debugging-port=9333", "INVITE": s["invite"], "WSLENV": "MARIGOLD_TEST:MARIGOLD_GUEST_KEY:WEBVIEW2_USER_DATA_FOLDER:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:INVITE:TELL"}
    app = subprocess.Popen([W + "/marigold-guest-test.exe"], env=e, cwd=W, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    node = subprocess.Popen(["/mnt/c/Program Files/nodejs/node.exe", "window.mjs"], env=e, cwd=W, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    good = False
    # The page says what it needs of the owner; the owner does it.
    for l in node.stdout:
        l = l.strip()
        if l.startswith("words "):
            for _ in range(50):
                w = ctl(do="state")["state"].get("waiting")
                if w: break
                time.sleep(0.2)
            assert w and w[1] == l[6:], f"the words: {w} and {l}"; ctl(do="allow", key=w[0], name="Sam"); print("ok the same words, let in", flush=True)
        elif l == "owner off": ctl(do="off")
        elif l == "owner on": ctl(do="on")
        elif l == "owner private": ctl(do="private", name="proj", on=True)
        else: print(l, flush=True); good = good or l == "done"
    node.wait(); assert good, "the window's test did not finish"
finally:
    if node: node.kill()
    subprocess.run(["taskkill.exe", "/IM", "marigold-guest-test.exe", "/T", "/F"], cwd="/mnt/c", capture_output=True)
    if app: app.wait()
    subprocess.run([R, "ctl", '{"do":"off"}'], env=env, capture_output=True)
    for n in ["proj", "readonly", "hidden"]: sh("marigold", "kill", n, ok=False)
    sh("marigold", "keeper", "stop", ok=False)
    if "-v" in sys.argv: print(open(H + "/.local/state/marigold/remote.log").read())
    for f in os.listdir(W):
        if f.endswith(".png"): shutil.copy(f"{W}/{f}", SHOTS)
    time.sleep(1); shutil.rmtree(T, ignore_errors=True); shutil.rmtree(W, ignore_errors=True)
