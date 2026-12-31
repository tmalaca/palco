"""Architecture size ratchets for concentration points.

A refactor may lower a limit; a new feature must extract a cohesive module
instead of raising a budget.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

LINE_BUDGETS: dict[str, int] = {
    "src/app.rs": 900,
    "src/app/media.rs": 760,
    "src/app/panels.rs": 820,
    "src/app/connect.rs": 820,
    "src/app/songs.rs": 700,
    "src/library.rs": 950,
    "src/song.rs": 980,
}

# Rules without screen or network: they may not use these.
PURE_FILES = ["src/above.rs", "src/invite.rs", "src/intake.rs", "src/concert.rs", "src/looptrack.rs", "src/sync.rs", "src/names.rs", "src/library.rs", "src/login.rs", "src/song.rs", "src/tone.rs", "src/pedal.rs", "src/chordpro.rs", "src/groups.rs", "src/pages.rs", "src/formats.rs", "src/flow.rs", "src/tab.rs", "src/overlyrics.rs"]
FORBIDDEN = ["egui", "eframe", "ureq", "std::net", "crate::app", "crate::cloud"]


def main() -> int:
    failures: list[str] = []
    for rel_path in PURE_FILES:
        text = (ROOT / rel_path).read_text(encoding="utf-8")
        failures += [f"{rel_path}: uses {name}" for name in FORBIDDEN if re.search(rf"\b{re.escape(name)}\b", text)]
    for rel_path, maximum in LINE_BUDGETS.items():
        path = ROOT / rel_path
        lines = len(path.read_text(encoding="utf-8").splitlines())
        if lines > maximum:
            failures.append(f"{rel_path}: {lines} lines (budget {maximum})")
    # No source or test file may grow past one thousand lines.
    for folder in ("src", "tests"):
        for path in sorted((ROOT / folder).rglob("*.rs")):
            lines = len(path.read_text(encoding="utf-8").splitlines())
            if lines > 1000:
                failures.append(f"{path.relative_to(ROOT)}: {lines} lines (limit 1000)")
    if failures:
        print("Architecture checks failed:", file=sys.stderr)
        for failure in failures:
            print(f"- {failure}", file=sys.stderr)
        print("Extract a cohesive module instead of raising a limit, and keep screen and network out of the pure files.", file=sys.stderr)
        return 1
    print(f"Architecture checks passed for {len(LINE_BUDGETS)} file(s).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
