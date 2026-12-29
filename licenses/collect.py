import json
import pathlib
import subprocess
import sys

sys.stdout.reconfigure(encoding="utf-8")
command = ["cargo", "metadata", "--format-version", "1", "--locked"]
data = json.loads(subprocess.run(command, capture_output=True, check=True).stdout)
own = set(data["workspace_members"])
root = pathlib.Path(__file__).resolve().parent.parent
print("VibeView is free software. Source: https://github.com/Henny263462/vibeview\n")
for path in [root / "LICENSE", *sorted((root / "licenses").glob("*.txt"))]:
    print(f"{'=' * 80}\n{path.stem}\n{'-' * 80}\n{path.read_text(encoding='utf-8')}")
texts = {}
for package in sorted(data["packages"], key=lambda package: package["name"]):
    if package["id"] in own:
        continue
    folder = pathlib.Path(package["manifest_path"]).parent
    label = f"{package['name']} {package['version']} ({package['license'] or 'see file'})"
    found = [path for path in sorted(folder.iterdir()) if path.is_file() and path.name.upper().startswith(("LICEN", "COPYING", "NOTICE"))]
    if not found:
        texts.setdefault("Licence named in the package, no separate text included.", []).append(label)
    for path in found:
        texts.setdefault(path.read_text(encoding="utf-8", errors="replace").strip(), []).append(label)
for text, packages in texts.items():
    print("=" * 80)
    print("\n".join(packages))
    print("-" * 80)
    print(text + "\n")
