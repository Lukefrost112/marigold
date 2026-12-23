#!/usr/bin/env python3
"""Two real windows, the owner's and the guest's, over the internet: window.py <marigold-remote> <marigold.exe> <folder for pictures>
The owner's has a made-up home in WSL with a keeper of its own, the guest's a Linux that isn't there. Both run off the screen. Needs Node for Windows, and Plannotator here."""
import json, os, shutil, subprocess, sys, tempfile, time
ME = os.path.dirname(os.path.abspath(__file__)); R, EXE, SHOTS = map(os.path.abspath, sys.argv[1:4]); BIN = os.environ["HOME"] + "/.local/bin"
T = tempfile.mkdtemp(prefix="mr-"); H = T + "/home"; os.makedirs(SHOTS, exist_ok=True); NAMES = ["proj", "readonly", "hidden", "free"]
for d in ["home", "run", "bin", *("p/a/" + n for n in NAMES)]: os.makedirs(f"{T}/{d}")
os.chmod(T + "/run", 0o700)
env = {"HOME": H, "XDG_RUNTIME_DIR": T + "/run", "PATH": f"{ME}/bin:{BIN}:/usr/bin:/bin", "TERM": "xterm-256color", "LANG": "C.UTF-8"}
# What the window calls in Linux: the same programs, in the made-up home.
for name, real in [("marigold", BIN + "/marigold"), ("marigold-remote", R)]:
    with open(f"{T}/bin/{name}", "w") as f: f.write("#!/bin/sh\nexec env -i " + " ".join(f"'{k}={v}'" for k, v in env.items()) + f' {real} "$@"\n')
    os.chmod(f"{T}/bin/{name}", 0o755)
def sh(name, *a, ok=True):
    r = subprocess.run([f"{T}/bin/{name}", *a], capture_output=True, text=True, stdin=subprocess.DEVNULL)
    if ok and r.returncode: raise SystemExit(f"{name} {a}: {r.stderr or r.stdout}")
    return r.stdout
win = lambda p: subprocess.run(["wslpath", "-w", p], capture_output=True, text=True).stdout.strip()
# A program on a network folder is asked about by Windows, so they run from one of its own.
local = subprocess.run(["cmd.exe", "/c", "echo %TEMP%"], cwd="/mnt/c", capture_output=True, text=True).stdout.strip()
W = subprocess.run(["wslpath", "-u", local], capture_output=True, text=True).stdout.strip() + "/marigold-remote-windows"
shutil.rmtree(W, ignore_errors=True); apps = []; node = None
def window(who, port, place, **more):
    d = f"{W}/{who}"; os.makedirs(d); shutil.copy(EXE, f"{d}/marigold-test-{who}.exe"); shutil.copy(os.path.join(os.path.dirname(EXE), "WebView2Loader.dll"), d)
    json.dump(place, open(d + "/place.json", "w"))
    e = {"MARIGOLD_TEST": "1", "MARIGOLD_GUEST_VAULT": f"Marigold-test-{who}", "MARIGOLD_GUEST_KEY": win(W) + f"\\{who}\\guest.key", "WEBVIEW2_USER_DATA_FOLDER": win(W) + f"\\{who}\\profile", "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": f"--remote-debugging-port={port}", **more}
    apps.append(subprocess.Popen([f"{d}/marigold-test-{who}.exe"], env={**os.environ, **e, "WSLENV": ":".join(e)}, cwd=d, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
good = False
try:
    for i, n in enumerate(NAMES, 1): sh("marigold", "new", n, f"{T}/p/a/{n}", "-d", "--", "claude", "--resume", f"{str(i) * 8}-1111-1111-1111-111111111111")
    place = {**json.loads(sh("marigold", "where")), "distro": os.environ["WSL_DISTRO_NAME"]}; assert place["home"] == H, place
    window("owner", 9333, place, MARIGOLD_WSL_PROGRAM=f"{T}/bin/marigold")
    window("guest", 9334, {"distro": "NoSuchLinux", "home": "/home/none", "runtime": "/run/none"})
    shutil.copy(ME + "/window.mjs", W)
    node = subprocess.Popen(["/mnt/c/Program Files/nodejs/node.exe", "window.mjs"], cwd=W, stdout=subprocess.PIPE, text=True)
    for l in node.stdout: print(l.rstrip(), flush=True); good = l.strip() == "done"
    node.wait(); assert good, "the test did not finish"
    left = json.loads(sh("marigold-remote", "ctl", '{"do":"state"}')); assert not left["on"] and not left["state"]["online"], left; print("ok it is off in Linux too")
finally:
    if node: node.kill()
    for who in ["owner", "guest"]: subprocess.run(["taskkill.exe", "/IM", f"marigold-test-{who}.exe", "/T", "/F"], cwd="/mnt/c", capture_output=True)
    # The test's own Edge, known by its profile folder.
    subprocess.run(["powershell.exe", "-NoProfile", "-Command", "Get-CimInstance Win32_Process -Filter \"Name='msedge.exe'\" | ? { $_.CommandLine -like '*marigold-remote-windows*' } | % { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }"], cwd="/mnt/c", capture_output=True)
    for a in apps: a.wait()
    kept = b"Marigold-test-guest" in subprocess.run(["cmdkey.exe", "/list"], cwd="/mnt/c", capture_output=True).stdout and not os.path.exists(f"{W}/guest/guest.key"); subprocess.run(["cmdkey.exe", "/delete:Marigold-test-guest"], cwd="/mnt/c", capture_output=True); print("ok" if kept else "FAILED", "the guest's key was with the passwords, and in no file"); good = good and kept
    sh("marigold-remote", "off", ok=False)
    for n in NAMES: sh("marigold", "kill", n, ok=False)
    sh("marigold", "keeper", "stop", ok=False)
    if "-v" in sys.argv: subprocess.run(["grep", "-r", "", H + "/.local/state/marigold/remote.log"])
    for f in os.listdir(W):
        if f.endswith(".png"): shutil.copy(f"{W}/{f}", SHOTS)
    time.sleep(1); shutil.rmtree(T, ignore_errors=True); shutil.rmtree(W, ignore_errors=True)
sys.exit(not good)
