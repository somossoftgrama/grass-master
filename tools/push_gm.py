import json, subprocess, sys, os, subprocess as sp

ROOT = os.path.expanduser(os.environ.get("GM_REPO", "~/grass-master"))
OWNER, REPO = "somossoftgrama", "grass-master"
ACCT = os.environ["GM_GH_ACCOUNT"]

files = sp.check_output(["git", "ls-files"], cwd=ROOT, text=True).split("\n")
files = [f for f in files if f]
want = sys.argv[1] if len(sys.argv) > 1 else "all"
custom = sys.argv[2] if len(sys.argv) > 2 else None
if want == "main":
    files = [f for f in files if not f.startswith(".github/")]
elif want == "workflow":
    files = [f for f in files if f.startswith(".github/")]

import base64
upserts = []
for f in files:
    raw = open(os.path.join(ROOT, f), "rb").read()
    try:
        upserts.append({"path": f, "content": raw.decode("utf-8"), "encoding": "utf-8"})
    except UnicodeDecodeError:
        upserts.append({"path": f, "content": base64.b64encode(raw).decode("ascii"), "encoding": "base64"})

# files that exist on GitHub but were removed locally must be deleted in the same commit
deletes = []
if want == "all":
    rt = sp.run(["composio", "execute", "GITHUB_GET_A_TREE", "-d", json.dumps({"owner": OWNER, "repo": REPO, "tree_sha": "main", "recursive": "1"}), "--account", ACCT], capture_output=True, text=True)
    try:
        tree = json.loads(rt.stdout)["data"]["tree"]
        deletes = sorted(t["path"] for t in tree if t["type"] == "blob" and t["path"] not in set(files))
    except Exception as e:
        print("could not read the remote tree, no deletes:", e)

msg = custom or {
    "main": "Initial commit: Grass Master DSP core and CLAP wrapper",
    "workflow": "Add CI: build, test and validate on Windows and Linux",
    "all": "Initial commit: Grass Master",
}[want]
args = {"owner": OWNER, "repo": REPO, "branch": "main", "message": msg, "upserts": upserts, "deletes": deletes}
p = os.path.join(os.path.expanduser(os.environ.get("GM_WORK", "~/gm-work")), "push_args.json")
with open(p, "w", encoding="utf-8") as fh:
    json.dump(args, fh)
os.chmod(p, 0o600)
print("files:", len(upserts), "deletes:", deletes)

r = sp.run(["composio", "execute", "GITHUB_COMMIT_MULTIPLE_FILES", "-d", "@" + p, "--account", ACCT],
           capture_output=True, text=True)
os.remove(p)
out = r.stdout.strip()
try:
    d = json.loads(out)
    print("successful:", d.get("successful"), "| error:", d.get("error"))
    x = d.get("data", {})
    x = x.get("data", x) if isinstance(x, dict) else x
    if isinstance(x, dict):
        print({k: x.get(k) for k in ("new_commit_sha", "commit_sha", "sha", "message", "html_url") if k in x})
except Exception as e:
    print("parse error", e, out[:500], r.stderr[:500])
