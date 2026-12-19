"""Stock, instrumented timing at two verified Sokoban frame boundaries."""

from hashlib import sha256
import json
from pathlib import Path
from statistics import median
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import monotonic

ROOT = Path(__file__).resolve().parents[2]
SAKE = ROOT / "target/release/sake"
FIXTURE = ROOT / "target/games/sokoban/window/sokoban.exe"
INITIAL = "5b22617231e895cfee2b7ecb3cbffa723c978c551c5741f43db394eba31a4882"
CHANGED = "7b58c82c8457397e045320ecc55a1995dcf00108df62e2b75e86996ff3c55b08"


class ProbeError(ValueError):
    """A fixed diagnostic failure reason safe to print."""


def require(condition, reason):
    if not condition:
        raise ProbeError(reason)


def parse_frames(trace, prof, image, changed):
    require(len(trace) >= 10 and trace[0] == "sake-trace 4", "trace-format")
    require(trace[2] == f"image {image}", "trace-image")
    require(trace[-2] == "end Exited { code: 0, exception: None }", "trace-exit")
    require(len(prof) >= 2 and prof[0] == "sake-prof 2", "profile-format")
    require({"meta", "dropped=0", "unbalanced=0", "sampling=0"}
            <= set(prof[1].split()), "profile-meta")
    pixels = [line.split() for line in trace if line.startswith("frame ")]
    events = [row for row in map(str.split, prof)
              if row[:1] == ["event"] and row[3:4] == ["frame"]]
    require(not any(line.startswith("sound ") for line in trace), "unexpected-sound")
    require(len(pixels) == len(events) == 2, "frame-count")
    wall, virtual, hwnd = [], [], None
    for frame, event, digest in zip(pixels, events, (INITIAL, changed), strict=True):
        require(len(frame) == 9 and len(event) == 7, "frame-format")
        _, window, left, top, width, height, at, size, actual = frame
        require((left, top, width, height, size) == ("0", "0", "96", "80", "30720"),
                "frame-geometry")
        require(actual == digest, "frame-pixels")
        if hwnd is None:
            hwnd = window
        require(window == hwnd and int(window) > 0, "frame-window")
        require(event[2:] == [at, "frame", window, width, height], "frame-correspondence")
        wall.append(int(event[1]))
        virtual.append(int(at))
    require(0 <= virtual[0] <= virtual[1] and 0 < wall[0] < wall[1], "frame-clock")
    return wall[0], wall[1] - wall[0]


def observe(guest, image, moves, engine, deadline):
    with TemporaryDirectory() as path:
        work = Path(path)
        (work / "sokoban.exe").write_bytes(guest)
        (work / "moves.txt").write_bytes(moves)
        remaining = deadline - monotonic()
        require(remaining > 0, "probe-deadline")
        result = subprocess.run(
            [str(SAKE), "prof", "run", "sokoban.exe", "--engine", engine,
             "--no-guest", "--root", ".", "--steps", "50000000",
             "-o", "run.sakeprof", "--record", "run.trace"],
            cwd=work, capture_output=True, timeout=min(5, remaining), check=False,
        )
        require(result.returncode == 0, "sake-exit")
        trace = (work / "run.trace").read_text(encoding="utf-8").splitlines()
        prof = (work / "run.sakeprof").read_text(encoding="utf-8").splitlines()
        changed = CHANGED if moves == b"aq" else INITIAL
        return parse_frames(trace, prof, image, changed), result.stdout


def main():
    deadline = monotonic() + 30
    require(not any(p.is_file() and p.suffix.lower() == ".dll"
                    for p in FIXTURE.parent.iterdir()), "unexpected-fixture-dll")
    guest = FIXTURE.read_bytes()
    image = sha256(guest + b"\0name\0sokoban.exe\0arguments\0").hexdigest()
    reference = {moves: observe(guest, image, moves, "reference", deadline)[1]
                 for moves in (b"aq", b"xq")}
    require(reference[b"aq"] != reference[b"xq"], "stdout-control")

    def sample(moves):
        timing, stdout = observe(guest, image, moves, "optimizing", deadline)
        require(stdout == reference[moves], "stdout-parity")
        return timing

    accepted, controls, pairs = [], [], []
    for _ in range(3):
        a0 = sample(b"aq")
        controls.append(sample(b"xq"))
        a1 = sample(b"aq")
        accepted.extend((a0, a1))
        pairs.append((a0, a1))

    print("sake_first_board " + json.dumps({
        "clock": "profile_after_read_program_to_preflush",
        "move_samples": len(accepted),
        "noop_samples": len(controls),
        "engine_to_initial_ns_median": int(median(t[0] for t in accepted)),
        "initial_to_changed_ns_median": int(median(t[1] for t in accepted)),
        "noop_initial_to_second_ns_median": int(median(t[1] for t in controls)),
        "aa_engine_to_initial_ns_max_abs": max(abs(a[0] - b[0]) for a, b in pairs),
        "aa_initial_to_changed_ns_max_abs": max(abs(a[1] - b[1]) for a, b in pairs),
    }, sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except ProbeError as error:
        sys.exit(f"sake_first_board invalid: {error}")
    except (OSError, ValueError, subprocess.SubprocessError):
        sys.exit("sake_first_board invalid: unavailable or malformed measurement")
