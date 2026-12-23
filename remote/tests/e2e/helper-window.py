#!/usr/bin/env python3
"""The guest's computer runs jobs of the owner's, with two real windows: helper-window.py <marigold-remote> <marigold.exe> <folder for pictures>
As window.py, but the guest has a Linux as well: a second made-up home."""
import os, sys, threading
src = open(os.path.dirname(os.path.abspath(__file__)) + "/window.py").read().split("good = False\ntry:")[0]; __file__ = os.path.abspath(__file__); exec(src)
P = f"{T}/p/a/proj"; good = False
def write(p, t): os.makedirs(os.path.dirname(p), exist_ok=True); open(p, "w").write(t)
def answer(a):
    if a[0] == "alive":
        end = time.time() + 12
        while time.time() < end and subprocess.run(["pgrep", "-f", "^" + a[1]], capture_output=True).returncode == 0: time.sleep(0.2)
        r = {"code": int(time.time() >= end)}
    else:
        x = subprocess.run([f"{T}/bin/marigold-remote", "run", *a], cwd=P, capture_output=True, text=True, stdin=subprocess.DEVNULL); r = {"code": x.returncode, "out": x.stdout, "err": x.stderr}
    node.stdin.write(json.dumps(r) + "\n"); node.stdin.flush()
G = {**env, "HOME": T + "/ghome", "XDG_RUNTIME_DIR": T + "/grun"}
for d in ["ghome", "grun", "gbin"]: os.makedirs(f"{T}/{d}")
os.chmod(T + "/grun", 0o700)
for name, real in [("marigold", BIN + "/marigold"), ("marigold-remote", R)]:
    write(f"{T}/gbin/{name}", "#!/bin/sh\nexec env -i " + " ".join(f"'{k}={v}'" for k, v in G.items()) + f' {real} "$@"\n' if name == "marigold" else f'#!/bin/sh\n[ -e {T}/old ] && [ "$1" = help ] && echo "marigold-remote on | off | status" && exit 0\nP={G["PATH"]}; [ -e {T}/bare ] && P=/none\nexec /usr/bin/env -i ' + " ".join(f"'{k}={v}'" for k, v in G.items() if k != "PATH") + f' PATH="$P" {real} "$@"\n'); os.chmod(f"{T}/gbin/{name}", 0o755)
try:
    write(P + "/a.txt", "one\n"); write(P + "/.env", "SECRET=1"); subprocess.run(["git", "init", "-q", P])
    sh("marigold", "new", "proj", P, "-d", "--", "claude", "--resume", "11111111-1111-1111-1111-111111111111")
    place = {**json.loads(sh("marigold", "where")), "distro": os.environ["WSL_DISTRO_NAME"]}; assert place["home"] == H, place
    there = {**json.loads(subprocess.run([f"{T}/gbin/marigold", "where"], capture_output=True, text=True).stdout), "distro": os.environ["WSL_DISTRO_NAME"]}; assert there["home"] == T + "/ghome", there
    window("owner", 9333, place, MARIGOLD_WSL_PROGRAM=f"{T}/bin/marigold"); window("guest", 9334, there, MARIGOLD_WSL_PROGRAM=f"{T}/gbin/marigold")
    shutil.copy(__file__.replace(".py", ".mjs"), W)
    node = subprocess.Popen(["/mnt/c/Program Files/nodejs/node.exe", "helper-window.mjs"], cwd=W, stdout=subprocess.PIPE, stdin=subprocess.PIPE, text=True)
    for l in node.stdout:
        if l.startswith("run: "): threading.Thread(target=answer, args=(json.loads(l[5:]),), daemon=True).start(); continue
        if l.startswith("kill the guest"): subprocess.run(["taskkill.exe", "/IM", "marigold-test-guest.exe", "/F"], cwd="/mnt/c", capture_output=True); continue
        if l.startswith("guest's Linux: "): [os.path.exists(f"{T}/{x}") and os.remove(f"{T}/{x}") for x in ["old", "bare"]]; l.split()[-1] == "whole" or write(f"{T}/{l.split()[-1]}", ""); continue
        print(l.rstrip(), flush=True); good = l.strip() == "done"
    node.wait(); assert good, "the test did not finish"
finally:
    if node: node.kill()
    for who in ["owner", "guest"]: subprocess.run(["taskkill.exe", "/IM", f"marigold-test-{who}.exe", "/T", "/F"], cwd="/mnt/c", capture_output=True)
    # The test's own Edge, known by its profile folder.
    subprocess.run(["powershell.exe", "-NoProfile", "-Command", "Get-CimInstance Win32_Process -Filter \"Name='msedge.exe'\" | ? { $_.CommandLine -like '*marigold-remote-windows*' } | % { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }"], cwd="/mnt/c", capture_output=True)
    for a in apps: a.wait()
    kept = b"Marigold-test-guest" in subprocess.run(["cmdkey.exe", "/list"], cwd="/mnt/c", capture_output=True).stdout and not os.path.exists(f"{W}/guest/guest.key"); subprocess.run(["cmdkey.exe", "/delete:Marigold-test-guest"], cwd="/mnt/c", capture_output=True); print("ok" if kept else "FAILED", "the guest's key was with the passwords, and in no file"); good = good and kept
    sh("marigold-remote", "off", ok=False)
    for n in NAMES: sh("marigold", "kill", n, ok=False)
    sh("marigold", "keeper", "stop", ok=False); subprocess.run([f"{T}/gbin/marigold", "keeper", "stop"], capture_output=True)
    if "-v" in sys.argv: subprocess.run(["grep", "-r", "", H + "/.local/state/marigold/remote.log"])
    for f in os.listdir(W):
        if f.endswith(".png"): shutil.copy(f"{W}/{f}", SHOTS)
    time.sleep(1); shutil.rmtree(T, ignore_errors=True); shutil.rmtree(W, ignore_errors=True)
sys.exit(not good)
