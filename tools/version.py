import os
import re
import subprocess
import sys


def parts(tag):
    return tuple(int(part) for part in re.split(r"[.-]", tag.removeprefix("v").replace("dev.", "")))


tags = subprocess.run(["git", "tag", "--merged", "HEAD"], capture_output=True, text=True, check=True).stdout.split()
releases = sorted((tag for tag in tags if re.fullmatch(r"v\d+\.\d+\.\d+", tag)), key=parts)
builds = sorted((tag for tag in tags if re.fullmatch(r"v\d+\.\d+\.\d+-dev\.\d+", tag)), key=lambda tag: parts(tag)[3])
last = releases[-1] if releases else "v0.0.0"
start = subprocess.run(["git", "rev-list", "--max-parents=0", "HEAD"], capture_output=True, text=True, check=True).stdout.split()[-1]
wanted = os.environ.get("WANTED", "").strip().removeprefix("v")
if wanted:
    if not re.fullmatch(r"\d+\.\d+\.\d+", wanted):
        sys.exit(f"{wanted} is not a version like 0.2.0")
    if parts(wanted) <= parts(last):
        sys.exit(f"{wanted} is not newer than {last}")
    print(f"version={wanted}\nbefore={last if releases else start}")
else:
    major, minor, patch = parts(last)
    before = builds[-1] if builds and parts(builds[-1])[:3] > parts(last) else last if releases else start
    print(f"version={major}.{minor}.{patch + 1}-dev.{os.environ['GITHUB_RUN_NUMBER']}\nbefore={before}")
