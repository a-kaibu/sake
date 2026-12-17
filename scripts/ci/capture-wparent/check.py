"""Bounded structural check for a future observation; no Windows golden."""
from pathlib import Path
import argparse
import json
import re

MAX_BYTES = 65536
CAP = 48
BIT = r"0x0000000[01]"
WORD = r"0x[0-9a-f]{8}"


def fields(prefix, bits, words=()):
    parts = [prefix, *(f"{name}=({BIT})" for name in bits),
             *(f"{name}=({WORD})" for name in words)]
    return re.compile(" ".join(parts))


SETUP = fields("S", ("owner", "registered"), ("error",))
EVENT = re.compile(f"E msg=({WORD}) depth=({WORD}) default=({BIT}) nonzero=({BIT}) minus_one=({BIT}) cs=({BIT})")
CREATE_BITS = ("title_eq", "class_eq", "class_atom", "owner_eq", "parent_null",
               "menu_null", "params_eq")
CREATE_WORDS = ("x", "y", "w", "h", "style", "ex")
CREATE = fields("C", CREATE_BITS, CREATE_WORDS)
RESULT = re.compile(f"R ok=({BIT}) error=({WORD}) events=({WORD}) overflow=({BIT})")


class Invalid(ValueError):
    """Incomplete capture or malformed fixture framing, not differing Windows semantics."""


def require(ok, message):
    if not ok:
        raise Invalid(message)


def event_readout(row):
    """Project only values already parsed by the fixture's bounded grammar."""
    msg, depth, default, nonzero, minus_one, descriptor = row
    result = {
        "message": f"0x{msg:08x}",
        "depth": depth,
        "called_default": bool(default),
        "result_nonzero": bool(nonzero),
        "result_minus_one": bool(minus_one),
    }
    if descriptor is not None:
        bits = len(CREATE_BITS)
        result["create_struct"] = {
            **dict(zip(CREATE_BITS, map(bool, descriptor[:bits]), strict=True)),
            **dict(zip(CREATE_WORDS, (f"0x{x:08x}" for x in descriptor[bits:]), strict=True)),
        }
    return result


def check_scope(phases, mode):
    """Identify paths that were exercised, not expected Windows semantics."""
    gaps = []
    if mode == "d":
        vetoed = phases["create"]
        actual_veto = any(
            event["message"] == "0x00000081"
            and not event["called_default"]
            and not event["result_nonzero"]
            and "create_struct" in event
            for event in vetoed["ordered_events"]
        )
        if not actual_veto:
            gaps.append("create: no recorded WM_NCCREATE veto with CREATESTRUCT")
        if vetoed["ok"]:
            gaps.append("create: returned a window in the veto attempt")
    create, destroy = ("create", "destroy") if mode == "a" else ("retry", "retry_destroy")
    outcome = phases[create]
    if not outcome["ok"]:
        gaps.append(f"{create}: did not return a window")
    for message in ("0x00000081", "0x00000001"):
        if not any(event["message"] == message and "create_struct" in event
                   for event in outcome["ordered_events"]):
            gaps.append(f"{create}: no CREATESTRUCT for message {message}")
    cleanup = phases.get(destroy)
    if cleanup is None or not cleanup["ok"]:
        gaps.append(f"{destroy}: did not confirm cleanup")
    elif not cleanup["ordered_events"]:
        gaps.append(f"{destroy}: no observed callback")
    return {"paths_exercised": not gaps, "gaps": gaps}


def capture(raw, mode, *, readout=False):
    require(mode in ("a", "d"), "bad mode")
    require(0 < len(raw) <= MAX_BYTES and raw.endswith(b"\r\n"), "byte limit or CRLF")
    try:
        content = raw.decode("ascii")
    except UnicodeError as error:
        raise Invalid("non-ASCII record") from error
    rows = content[:-2].split("\r\n")
    require(len(rows) <= 400 and all(1 <= len(row) <= 300 for row in rows), "row limits")
    pos = 0

    def take(pattern):
        nonlocal pos
        require(pos < len(rows), "incomplete")
        match = re.fullmatch(pattern, rows[pos])
        require(match is not None, f"unexpected row {pos + 1}")
        pos += 1
        return tuple(int(x, 16) for x in match.groups())

    take(f"M {mode}")
    owned, registered, setup_error = take(SETUP)
    require(owned and registered, "ordinary W class setup was not reached")
    phases = {}

    def observe(phase):
        take(f"P {phase}")
        observed = []
        previous_depth = 0
        while pos < len(rows) and rows[pos].startswith("E "):
            require(len(observed) < CAP, "event bound")
            msg, depth, default, nonzero, minus_one, has_create = take(EVENT)
            # Instrumentation invariants, not expected USER32 sequences or outcomes.
            veto = mode == "d" and phase == "create" and msg == 0x81
            require(default == int(not veto) and (not veto or not nonzero), "veto instrumentation")
            require(1 <= depth <= previous_depth + 1 and minus_one <= nonzero, "event flags")
            require(not has_create or msg in (0x1, 0x81), "descriptor on non-create message")
            descriptor = take(CREATE) if has_create else None
            if descriptor:
                require(not (descriptor[1] and descriptor[2]), "class string and atom are exclusive")
            observed.append((msg, depth, default, nonzero, minus_one, descriptor))
            previous_depth = depth
        ok, error, count, overflow = take(RESULT)
        require(not overflow and count == len(observed), "incomplete event buffer")
        phases[phase] = {
            "ok": bool(ok),
            "last_error": f"0x{error:08x}",
            "messages": len(observed),
            "nc_create_seen": any(e[0] == 0x81 for e in observed),
            "descriptors_seen": sum(e[5] is not None for e in observed),
            "veto_observed": any(e[2] == 0 for e in observed),
        }
        if readout:
            phases[phase]["ordered_events"] = [event_readout(row) for row in observed]
        return bool(ok)

    if observe("create"):
        observe("destroy")
    if mode == "d" and observe("retry"):
        observe("retry_destroy")
    take("Z")
    require(pos == len(rows), "trailing data")
    result = {"mode": mode, "setup_last_error": f"0x{setup_error:08x}", "phases": phases}
    if readout:
        result["scope"] = check_scope(phases, mode)
    return result


def self_test():
    """Synthetic framing cases only; values are intentionally not an oracle."""
    desc = ("C title_eq=0x00000000 class_eq=0x00000001 class_atom=0x00000000 owner_eq=0x00000001 "
            "parent_null=0x00000001 menu_null=0x00000001 params_eq=0x00000001 "
            "x=0x00000004 y=0xfffffff9 w=0x00000099 h=0x0000009a style=0x82131000 ex=0x00000089")

    def event(msg, depth=1, default=1, nonzero=1, minus_one=0, cs=0):
        return (f"E msg=0x{msg:08x} depth=0x{depth:08x} default=0x{default:08x} "
                f"nonzero=0x{nonzero:08x} minus_one=0x{minus_one:08x} cs=0x{cs:08x}")

    def case(mode, phases):
        rows = [f"M {mode}", "S owner=0x00000001 registered=0x00000001 error=0x00000019"]
        for name, ok, children in phases:
            rows += [f"P {name}", *children,
                     f"R ok=0x{ok:08x} error=0x00001234 events=0x{sum(r.startswith('E ') for r in children):08x} overflow=0x00000000"]
        return ("\r\n".join([*rows, "Z"]) + "\r\n").encode("ascii")

    a = case("a", [
        ("create", 1, [event(0x423), event(0x81, depth=2, cs=1), desc, event(0x330)]),
        ("destroy", 0, [event(0x23, nonzero=0)]),
    ])
    d = case("d", [
        ("create", 0, [event(0x81, default=0, nonzero=0, cs=1), desc]),
        ("retry", 1, [event(0x1, cs=1), desc]),
        ("retry_destroy", 1, []),
    ])
    assert capture(a, "a")["phases"]["destroy"]["ok"] is False
    assert capture(d, "d")["phases"]["create"]["veto_observed"]
    assert not capture(case("a", [("create", 0, [])]), "a")["phases"]["create"]["nc_create_seen"]
    assert not capture(case("d", [("create", 0, []), ("retry", 0, [])]), "d")["phases"]["create"]["veto_observed"]
    assert capture(case("d", [("create", 1, [event(0x81, default=0, nonzero=0)]), ("destroy", 1, []),
                               ("retry", 0, [])]), "d")["phases"]["create"]["ok"]

    bad = [
        (a, "d"),
        (a.replace(b"\r\n", b"\n"), "a"),
        (a + b"Z\r\n", "a"),
        (a[:a.index(b"E msg=")], "a"),
        (a.replace(b"P destroy", b"P retry"), "a"),
        (a.replace(b"overflow=0x00000000", b"overflow=0x00000001"), "a"),
        (a.replace(b"events=0x00000003", b"events=0x00000004"), "a"),
        (a.replace(b"title_eq=", b"raw_pointer="), "a"),
        (a.replace(b"msg=0x00000423", b"msg=0x0000DEAD"), "a"),
        (a.replace(b"depth=0x00000001", b"depth=0x00000003", 1), "a"),
        (a.replace(b"default=0x00000001", b"default=0x00000000", 1), "a"),
        (a.replace(b"msg=0x00000081", b"msg=0x00000082"), "a"),
        (a.replace(b"registered=0x00000001", b"registered=0x00000000", 1), "a"),
        (d.replace(b"nonzero=0x00000000", b"nonzero=0x00000001", 1), "d"),
        (d.replace(b"class_atom=0x00000000", b"class_atom=0x00000001"), "d"),
        (d.replace(b"P retry_destroy", b"P destroy"), "d"),
        (d.replace(b"Z\r\n", b"\xff\r\n"), "d"),
        (case("a", [("create", 0, [event(1)] * (CAP + 1))]), "a"),
        (b"X" * MAX_BYTES + b"\r\n", "a"),
    ]
    for index, (raw, mode) in enumerate(bad):
        try:
            capture(raw, mode)
        except Invalid:
            pass
        else:
            raise AssertionError(f"accepted malformed synthetic case {index}")
    print(f"synthetic framing controls: 5 accepted, {len(bad)} rejected; no native outcomes")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--self-test", action="store_true")
    p.add_argument("--readout", action="store_true",
                   help="retain ordered allowlisted callbacks/CREATESTRUCT fields and report unexercised paths")
    p.add_argument("mode", nargs="?", choices=("a", "d"))
    p.add_argument("output", nargs="?", type=Path)
    args = p.parse_args()
    if args.self_test and not args.readout and args.mode is None and args.output is None:
        self_test()
    elif not args.self_test and args.mode and args.output:
        try:
            with args.output.open("rb") as src:
                raw = src.read(MAX_BYTES + 1)
            print(json.dumps(capture(raw, args.mode, readout=args.readout), sort_keys=True))
        except (Invalid, OSError) as error:
            p.exit(1, f"incomplete/invalid observation: {error}\n")
    else:
        p.error("use --self-test or [--readout] MODE OUTPUT")


if __name__ == "__main__":
    main()
