"""Count exact body repeats and section bytes; not a Wasm validator or speed test."""

from collections import Counter
from hashlib import sha256
from pathlib import Path
import json
import sys
import unittest

MAGIC = b"\0asm\x01\0\0\0"
MAX_SIZE = 64 * 1024 * 1024
# Core binary order is not numeric: tag (13) and data count (12) are earlier.
ORDER = {sid: i for i, sid in enumerate((1, 2, 3, 4, 5, 13, 6, 7, 8, 9, 12, 10, 11), 1)}


def u32(data, pos, end):
    value = 0
    for shift in (0, 7, 14, 21, 28):
        if pos >= end:
            raise ValueError("truncated u32")
        byte = data[pos]
        pos += 1
        if shift == 28 and byte > 15:
            raise ValueError("u32 overflow")
        value |= (byte & 127) << shift
        if byte < 128:
            return value, pos
    raise ValueError("u32 overflow")


def census(data):
    if len(data) > MAX_SIZE or not data.startswith(MAGIC):
        raise ValueError("bad core module magic or size")
    pos, order = len(MAGIC), 0
    declared = actual = 0
    sections, bodies = Counter(), Counter()
    while pos < len(data):
        start = pos
        sid = data[pos]
        length, pos = u32(data, pos + 1, len(data))
        end = pos + length
        if end > len(data):
            raise ValueError("truncated section")
        if sid:
            rank = ORDER.get(sid, 0)
            if rank <= order:
                raise ValueError("unknown, repeated or misordered standard section")
            order = rank
        sections[sid] += end - start
        if sid == 3:
            declared, cursor = u32(data, pos, end)
            if declared > end - cursor:
                raise ValueError("too many function declarations")
            for _ in range(declared):
                _, cursor = u32(data, cursor, end)
            if cursor != end:
                raise ValueError("trailing function section bytes")
        if sid == 10:
            actual, cursor = u32(data, pos, end)
            if actual > (end - cursor) // 3:
                raise ValueError("too many bodies")
            for _ in range(actual):
                size, cursor = u32(data, cursor, end)
                if size < 2 or cursor + size > end:
                    raise ValueError("invalid function body size")
                body = data[cursor:cursor + size]
                if body[-1] != 0x0b:
                    raise ValueError("missing final end opcode")
                bodies[body] += 1
                cursor += size
            if cursor != end:
                raise ValueError("trailing code section bytes")
        pos = end
    if actual != declared:
        raise ValueError("function and body counts differ")
    return {
        "sha256": sha256(data).hexdigest(),
        "file_bytes": len(data),
        "section_framed_bytes": dict(sections),
        "function_bodies": actual,
        "body_payload_bytes": sum(len(b) * n for b, n in bodies.items()),
        "duplicate_groups": sum(n > 1 for n in bodies.values()),
        "extra_identical_bodies": sum(n - 1 for n in bodies.values()),
        "extra_identical_body_payload_bytes_not_a_savings_estimate": sum(
            len(b) * (n - 1) for b, n in bodies.items()
        ),
        "top_group_extra_payload_bytes": sorted(
            (len(b) * (n - 1) for b, n in bodies.items() if n > 1), reverse=True
        )[:8],
    }


class SelfCheck(unittest.TestCase):
    # framing-only fixture with three bodies, two exact equals and one near match.
    sample = MAGIC + b"\x01\x04\x01\x60\x00\x00\x03\x04\x03\x00\x00\x00" + (
        b"\x0a\x0b\x03\x02\x00\x0b\x02\x00\x0b\x03\x00\x01\x0b"
    )

    def test_exact_full_bodies_and_framing(self):
        result = census(self.sample)
        self.assertEqual(result["function_bodies"], 3)
        self.assertEqual(result["body_payload_bytes"], 7)
        self.assertEqual(result["extra_identical_bodies"], 1)
        self.assertEqual(result["extra_identical_body_payload_bytes_not_a_savings_estimate"], 2)
        self.assertEqual(sum(result["section_framed_bytes"].values()) + len(MAGIC), len(self.sample))

    def test_reject_bad_framing(self):
        for bad in (self.sample[:-1], self.sample + b"\x03\x01\x00",
                    self.sample + b"\x00\x80\x80\x80\x80\x10",
                    MAGIC + b"\x03\x02\x01\x00", self.sample[:-1] + b"\x00"):
            with self.assertRaises(ValueError):
                census(bad)


def main():
    if len(sys.argv) != 3:
        raise SystemExit("usage: wasm-body-census.py BEFORE.wasm AFTER.wasm")
    for label, path in zip(("before", "after"), sys.argv[1:], strict=True):
        with Path(path).open("rb") as file:
            result = census(file.read(MAX_SIZE + 1))
        print("wasm_body_census " + json.dumps({"side": label, **result}, sort_keys=True))


if __name__ == "__main__":
    main()
