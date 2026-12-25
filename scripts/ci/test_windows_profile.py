"""Windows 実機の機種差にも、値・位置・件数が違えば失敗を要求する。"""

from contextlib import redirect_stderr
from io import StringIO
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from windows_profile import check, difference


class Profile(unittest.TestCase):
    def test_only_the_recorded_spi_change_matches(self):
        base = Path("guest/spi.golden").read_bytes()
        record = Path("scripts/ci/windows-2025/spi.diff").read_text(encoding="ascii").splitlines()
        old, new = (line[1:].encode() for line in record[-2:])
        self.assertEqual(base.count(old), 1)
        native = base.replace(old, new)
        self.assertEqual(difference("spi", base, native), record)
        for bad in (base, native + b"extra\r\n", native[1:], native.replace(new, new + b"!")):
            self.assertNotEqual(difference("spi", base, bad), record)
        with self.assertRaises(ValueError):
            difference("spi", base, native.replace(b"\r\n", b"\n"))

    def test_code_page_bytes_outside_ascii_are_compared(self):
        base = Path("guest/editchild.golden").read_bytes()
        record = Path("scripts/ci/windows-2025/editchild.diff").read_text(encoding="ascii").splitlines()
        lines = base.split(b"\r\n")
        self.assertTrue(any(line.isascii() is False for line in lines))
        lines[42] = record[-1][1:].encode()
        native = b"\r\n".join(lines)
        self.assertEqual(difference("editchild", base, native), record)
        at = next(i for i, byte in enumerate(native) if byte >= 0x80)
        self.assertNotEqual(difference("editchild", base, native[:at] + b"\xff" + native[at + 1:]), record)

    def test_dll_allows_only_the_two_measured_thread_attach_orders(self):
        golden = Path("guest/dll.golden")
        profile = Path("scripts/ci/windows-2025/dll.diff")
        base = golden.read_bytes()
        recorded = profile.read_text(encoding="ascii").splitlines()
        canonical = b"".join(line[1:].encode() + b"\r\n" for line in recorded[-4:-2])
        alternate = b"".join(line[1:].encode() + b"\r\n" for line in recorded[-2:])
        self.assertEqual(base.count(canonical), 1)
        observed = base.replace(canonical, alternate)
        self.assertEqual(difference("dll", base, observed), recorded)

        tls = b"log.0x00000005.worker=0x00540002\r\n"
        entry = b"log.0x00000006.worker=0x00570099\r\n"
        with TemporaryDirectory() as tmp, redirect_stderr(StringIO()):
            native = Path(tmp) / "native.txt"
            for ok in (base, observed):
                native.write_bytes(ok)
                self.assertTrue(check(profile, golden, native))
            for bad in (
                observed.replace(alternate, b""),
                observed.replace(tls + entry, entry + tls),
                observed.replace(b"thread.code=0x00000003", b"thread.code=0x00000004"),
                observed + b"extra\r\n",
            ):
                self.assertNotEqual(bad, observed)
                native.write_bytes(bad)
                self.assertFalse(check(profile, golden, native))
            native.write_bytes(observed.replace(b"\r\n", b"\n"))
            with self.assertRaises(ValueError):
                check(profile, golden, native)

    def test_dsound_needs_no_profile(self):
        # guest/dsound.c は機械で変わる音声装置 (名前・GUID・数) を書かないので、実機の差分の記録を持たない。
        self.assertFalse(Path("scripts/ci/windows-2025/dsound.diff").exists())

    def test_vertical_blank_is_specific_to_scanline(self):
        base = b"dd2-scanline=0x00000000\r\n"
        blank = b"dd2-scanline=0x88760219\r\n"
        self.assertFalse(difference("ddver", base, blank))
        self.assertTrue(difference("ddver", base, blank.replace(b"219", b"218")))
        self.assertTrue(difference("ddver", base, blank.replace(b"scanline", b"pitch")))
        self.assertTrue(difference("other", base, blank))

    def test_ddenum_vertical_blank_keeps_the_rest_of_the_profile_exact(self):
        ok = b"scanline=0x00000000\r\n"
        blank = b"scanline=0x88760219\r\n"
        before = b"edm-n=0x00000019\r\nvidmem=0xffff0000,0xff1e0000\r\n"
        measured = b"edm-n=0x00000027\r\nvidmem=0xffff0000,0xffcf0000\r\n"
        after = b"vblank=0x00000000\r\n"
        golden = before + ok + after
        expected = difference("ddenum", golden, measured + ok + after)
        self.assertTrue(expected)
        self.assertEqual(difference("ddenum", golden, measured + blank + after), expected)
        for bad in (
            measured + b"scanline=0x88760218\r\n" + after,
            measured + b"scanline=0x88760219!\r\n" + after,
            measured + blank + blank + after,
            measured + after + blank,
            measured + ok + b"vblank=0x88760219\r\n",
            measured.replace(b"0xffcf0000", b"0xffcf0001") + blank + after,
            measured.replace(b"0x00000027", b"0x00000026") + blank + after,
        ):
            self.assertNotEqual(difference("ddenum", golden, bad), expected)
        self.assertNotEqual(difference("other", golden, measured + ok + after),
                            difference("other", golden, measured + blank + after))


if __name__ == "__main__":
    unittest.main()
