#!/usr/bin/env python3
"""Contract tests for the Rune pin checker using temporary manifests."""
from pathlib import Path
import subprocess
import sys
import tempfile

CHECKER = Path(__file__).with_name("check-rune-pins.py")
URL = "https://github.com/anomalyco/rune"


def run(root: Path, rune: str, app: str) -> subprocess.CompletedProcess[str]:
    (root / "rune.toml").write_text(rune)
    (root / "Cargo.toml").write_text(app)
    return subprocess.run(
        [
            sys.executable,
            str(CHECKER),
            "--rune-manifest",
            str(root / "rune.toml"),
            "--manifest",
            str(root / "Cargo.toml"),
            "--lock",
            "",
        ],
        capture_output=True,
        text=True,
        check=False,
    )


def main() -> int:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        good_rune = "[workspace]\nmembers = []\n"
        good_app = f'[workspace]\nmembers = []\n[workspace.dependencies]\nrune = {{ git = "{URL}", rev = "abc123" }}\n'
        assert run(root, good_rune, good_app).returncode == 0

        missing_rev = f'[workspace]\nmembers = []\n[dependencies]\nrune = {{ git = "{URL}" }}\n'
        assert run(root, good_rune, missing_rev).returncode == 1

        divergent = good_app + f'[patch.crates-io]\nfoo = {{ git = "{URL}", rev = "def456" }}\n'
        assert run(root, good_rune, divergent).returncode == 1

        patched_rune = good_rune + f'[patch.crates-io]\nfoo = {{ git = "{URL}", rev = "abc123" }}\n'
        assert run(root, patched_rune, good_app).returncode == 1
    print("Rune pin checker tests passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
