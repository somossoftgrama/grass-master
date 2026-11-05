import os
import json, subprocess, sys, time

ACCT = os.environ["GM_GH_ACCOUNT"]
def run(slug, args):
    r = subprocess.run(["composio", "execute", slug, "-d", json.dumps(args), "--account", ACCT],
                       capture_output=True, text=True)
    try:
        d = json.loads(r.stdout)
    except Exception:
        return None, r.stdout[:300] + r.stderr[:300]
    x = d.get("data", {})
    x = x.get("data", x) if isinstance(x, dict) else x
    if d.get("storedInFile") and not (isinstance(x, dict) and x):
        x = {"storedInFile": True, "outputFilePath": d["outputFilePath"]}
    if isinstance(x, dict) and x.get("storedInFile"):
        x = json.load(open(x["outputFilePath"]))
        x = x.get("data", x)
        x = x.get("data", x) if isinstance(x, dict) else x
    return x, d.get("error")

deadline = time.time() + int(sys.argv[1]) if len(sys.argv) > 1 else time.time() + 240
while True:
    x, err = run("GITHUB_LIST_WORKFLOW_RUNS_FOR_A_REPOSITORY",
                 {"owner": "somossoftgrama", "repo": "grass-master", "per_page": 3})
    runs = (x or {}).get("workflow_runs", []) if isinstance(x, dict) else []
    if not runs:
        print("sin runs todavia", err)
    for r in runs[:3]:
        print(r["id"], r["name"], r["event"], r["status"], r["conclusion"], r["head_sha"][:7])
    top = runs[0] if runs else None
    if top and top["status"] == "completed":
        break
    if time.time() > deadline:
        print("timeout de espera")
        break
    time.sleep(40)
if top:
    jx, err = run("GITHUB_LIST_JOBS_FOR_A_WORKFLOW_RUN",
                  {"owner": "somossoftgrama", "repo": "grass-master", "run_id": top["id"]})
    for j in (jx or {}).get("jobs", []) if isinstance(jx, dict) else []:
        print("JOB", j["name"], j["status"], j["conclusion"])
        for s in j.get("steps", []):
            if s.get("conclusion") not in ("success", "skipped", None) or s.get("status") == "in_progress":
                print("   step", s["name"], s["status"], s["conclusion"])
