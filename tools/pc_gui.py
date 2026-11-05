import json, os, subprocess, sys, time

KEY = os.path.expanduser(os.environ.get("GM_PC_KEY", "~/.ssh/id_ed25519"))
PC = os.environ["GM_PC"]
SCR = os.path.expanduser(os.environ.get("GM_WORK", "~/gm-work"))
CLI = r'"C:\Program Files\SoundCraft\soundcraft-cli.exe"'
PORT = 7981
PCUSER = os.environ.get("GM_PC_USERDIR", "C:/Users/YOUR_USER")  # Windows user folder on the test PC
GT = (PCUSER + "/AppData/Local/Temp/gt").replace("/", "\\")


def ssh(cmd, timeout=120):
    r = subprocess.run(["ssh", "-i", KEY, "-o", "BatchMode=yes", "-o", "ConnectTimeout=15", PC, cmd], capture_output=True, text=True, timeout=timeout)
    return (r.stdout + r.stderr).replace("\r", "")


def app(method, params=None, timeout=60):
    arg = ""
    if params is not None:
        arg = ' "' + json.dumps(params).replace('"', '\\"') + '"'
    return ssh(f"{CLI} app --port {PORT} {method}{arg}", timeout)


def screenshot(name):
    ssh(f'del "{GT}\\desk.png" 2>nul & schtasks /run /tn GM_TEST_shot')
    for _ in range(20):
        time.sleep(1)
        if "desk.png" in ssh(f'dir /b "{GT}\\desk.png" 2>nul'):
            time.sleep(1)
            break
    local = os.path.join(SCR, name)
    subprocess.run(["scp", "-q", "-i", KEY, "-o", "BatchMode=yes", f"{PC}:{PCUSER}/AppData/Local/Temp/gt/desk.png", local], check=True)
    print("saved", local)


if __name__ == "__main__":
    step = sys.argv[1]
    if step == "launch":
        print(ssh(f'schtasks /run /tn GM_TEST_launch').strip())
        for i in range(25):
            time.sleep(1)
            out = ssh(f'netstat -ano | findstr ":{PORT}"')
            if "LISTENING" in out:
                print("control port up after", i + 1, "s")
                break
        else:
            print("PORT NEVER CAME UP")
        print("pid:", ssh(f'type "{GT}\\sc.pid"').strip())
    elif step == "insert":
        print(app("engine.execute", {"command": "file.import_audio", "params": {"path": PCUSER + "/AppData/Local/Temp/gt/music.wav"}})[:300])
        time.sleep(2)
        print(app("engine.execute", {"command": "mix.insert", "params": {"track": "music", "slot": 0, "plugin": "clap:com.softgrama.grass-master"}})[:400])
        time.sleep(5)
        screenshot("pc_gui1.png")
    elif step == "shot":
        screenshot(sys.argv[2])
    elif step == "app":
        print(app(sys.argv[2], json.loads(sys.argv[3]) if len(sys.argv) > 3 else None)[:1500])
