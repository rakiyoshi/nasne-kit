"""Stage a verified PR screenshot artifact without executing its contents."""

import io
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import zipfile

MAX_REPORT_BYTES = 100 * 1024 * 1024


def api(path, *, binary=False):
    data = subprocess.check_output(["gh", "api", f"repos/{os.environ['GITHUB_REPOSITORY']}/{path}"])
    return data if binary else json.loads(data)


def prepare(run_id, site):
    if not re.fullmatch(r"[1-9][0-9]*", run_id):
        raise ValueError("Invalid workflow run ID")
    run = api(f"actions/runs/{run_id}")
    if (run["path"] != ".github/workflows/web-screenshots.yml"
            or run["event"] != "pull_request" or run["conclusion"] != "success"):
        raise ValueError("Expected a successful Web screenshots PR run")

    # Fork runs can omit pull_requests; GitHub's commit association is the fallback.
    candidates = run["pull_requests"] or api(f"commits/{run['head_sha']}/pulls")
    current = []
    for candidate in candidates:
        pr = api(f"pulls/{int(candidate['number'])}")
        if (pr["state"] == "open" and pr["head"]["sha"] == run["head_sha"]
                and pr["base"]["repo"]["full_name"] == os.environ["GITHUB_REPOSITORY"]):
            current.append(pr["number"])
    if len(current) != 1:
        print("Skipping a closed, outdated, or ambiguous PR run.")
        return None
    number = int(current[0])
    if number < 1:
        raise ValueError("Invalid PR number")
    target = site / "pr" / str(number)
    previous = target / "run-id.txt"
    if previous.exists() and int(previous.read_text()) > int(run_id):
        print("Skipping an older workflow run.")
        return None

    artifacts = api(f"actions/runs/{run_id}/artifacts?name=nasne-web-screenshots")["artifacts"]
    if len(artifacts) != 1 or artifacts[0]["expired"]:
        raise ValueError("Expected one unexpired screenshot artifact")
    if artifacts[0]["size_in_bytes"] > MAX_REPORT_BYTES:
        raise ValueError("Screenshot archive exceeds 100 MiB")
    archive = api(f"actions/artifacts/{int(artifacts[0]['id'])}/zip", binary=True)
    with zipfile.ZipFile(io.BytesIO(archive)) as report:
        files = report.infolist()
        names = [file.filename for file in files]
        if "index.html" not in names or len(set(names)) != len(names):
            raise ValueError("Missing report index or duplicate archive paths")
        if sum(file.file_size for file in files) > MAX_REPORT_BYTES:
            raise ValueError("Screenshot report exceeds 100 MiB")
        for file in files:
            if (not re.fullmatch(r"index\.html|data/|data/[0-9a-f]+\.png", file.filename)
                    or stat.S_ISLNK(file.external_attr >> 16)):
                raise ValueError("Unexpected file in screenshot report")
        if target.exists():
            shutil.rmtree(target)
        for file in files:
            if not file.is_dir():
                destination = target / file.filename
                destination.parent.mkdir(parents=True, exist_ok=True)
                destination.write_bytes(report.read(file))

    previous.write_text(run_id + "\n")
    (site / ".nojekyll").touch()
    return number


if __name__ == "__main__":
    number = prepare(sys.argv[1], Path(sys.argv[2]))
    if number is not None:
        with open(os.environ["GITHUB_OUTPUT"], "a") as output:
            output.write(f"pr={number}\n")
