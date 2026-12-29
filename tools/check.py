import subprocess
import sys

names = subprocess.run(["git", "ls-files", "-co", "--exclude-standard", "crates/*.rs"], capture_output=True, text=True).stdout.split()
bad = []
for name in names:
    lines = open(name, encoding="utf-8").read().splitlines()
    if len(lines) > 300:
        bad.append(f"{name}: {len(lines)} lines")
    bad += [f"{name}:{number + 1}: comment" for number, line in enumerate(lines) if line.strip().startswith("//")]
print("\n".join(bad) or "ok")
sys.exit(bool(bad))
