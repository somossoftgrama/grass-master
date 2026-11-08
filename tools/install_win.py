"""Download the Windows artifact of the latest successful CI run of somossoftgrama/grass-master,
verify it, install it on the home PC (per user CLAP folder) and confirm the hash there.
Never prints the signed download URL."""
import hashlib, json, os, subprocess, sys, zipfile

PCUSER = os.environ.get("GM_PC_USERDIR", "C:/Users/YOUR_USER")  # Windows user folder on the test PC
ACCT = os.environ["GM_GH_ACCOUNT"]
OWNER, REPO = "somossoftgrama", "grass-master"
SCR = os.path.expanduser(os.environ.get("GM_WORK", "~/gm-work"))
KEY = os.path.expanduser(os.environ.get("GM_PC_KEY", "~/.ssh/id_ed25519"))
PC = os.environ["GM_PC"]
PCUSER = os.environ.get("GM_PC_USERDIR", "C:/Users/YOUR_USER")  # Windows user folder on the test PC
DEST = (PCUSER + "/AppData/Local/Programs/Common/CLAP/grass-master.clap").replace("/", "\\")
TMP = (PCUSER + "/AppData/Local/Temp/grass-master.clap").replace("/", "\\")


def gh(slug, args):
    r = subprocess.run(["composio", "execute", slug, "-d", json.dumps(args), "--account", ACCT], capture_output=True, text=True)
    d = json.loads(r.stdout)
    if not d.get("successful"):
        raise SystemExit(f"{slug} failed: {d.get('error')}")
    x = d.get("data", {})
    x = x.get("data", x) if isinstance(x, dict) else x
    if d.get("storedInFile") and not (isinstance(x, dict) and x):
        x = {"storedInFile": True, "outputFilePath": d["outputFilePath"]}
    if isinstance(x, dict) and x.get("storedInFile"):
        x = json.load(open(x["outputFilePath"]))
        x = x.get("data", x)
        x = x.get("data", x) if isinstance(x, dict) else x
    return x


def sh(cmd):
    r = subprocess.run(cmd, capture_output=True, text=True, encoding="cp850", errors="replace")
    return r.returncode, (r.stdout + r.stderr).replace("\r", "")


runs = gh("GITHUB_LIST_WORKFLOW_RUNS_FOR_A_REPOSITORY", {"owner": OWNER, "repo": REPO, "per_page": 5, "status": "success"})["workflow_runs"]
run = runs[0]
if len(sys.argv) > 1:
    assert run["head_sha"].startswith(sys.argv[1]), f"latest successful run is {run['head_sha'][:7]}, wanted {sys.argv[1]}"
print("run", run["id"], run["head_sha"][:7], run["conclusion"])
arts = gh("GITHUB_LIST_WORKFLOW_RUN_ARTIFACTS", {"owner": OWNER, "repo": REPO, "run_id": run["id"]})["artifacts"]
art = next(a for a in arts if a["name"] == "grass-master-windows-x64")
x = gh("GITHUB_DOWNLOAD_AN_ARTIFACT", {"owner": OWNER, "repo": REPO, "artifact_id": art["id"], "archive_format": "zip"})
url = x["artifact_file"]["s3url"]
zp = os.path.join(SCR, "grass-win.zip")
rc, out = sh(["curl", "-fsS", "-o", zp, url])
assert rc == 0, "download failed"
outdir = os.path.join(SCR, "grass-win")
os.makedirs(outdir, exist_ok=True)
zipfile.ZipFile(zp).extractall(outdir)
clap = os.path.join(outdir, "grass-master.clap")
want = open(clap + ".sha256").read().split()[0]
got = hashlib.sha256(open(clap, "rb").read()).hexdigest()
assert want == got, f"hash mismatch {want} {got}"
b = open(clap, "rb").read()
assert b[:2] == b"MZ", "not a PE file"
print("artifact ok", len(b), "bytes", got)

rc, out = sh(["scp", "-i", KEY, "-o", "BatchMode=yes", clap, f"{PC}:{TMP.replace(chr(92), '/')}"])
assert rc == 0, out
rc, out = sh(["ssh", "-i", KEY, "-o", "BatchMode=yes", PC, f'copy /Y "{TMP}" "{DEST}"'])
print(out.strip().splitlines()[-1] if out.strip() else out)
rc, out = sh(["ssh", "-i", KEY, "-o", "BatchMode=yes", PC, f'certutil -hashfile "{DEST}" SHA256'])
remote = [l.strip() for l in out.splitlines() if len(l.strip()) == 64]
print("PC hash   ", remote[0] if remote else out)
print("MATCH" if remote and remote[0] == got else "MISMATCH")
