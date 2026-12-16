"""Windows 実機の機種差にも、値・位置・件数が違えば失敗を要求する。"""

from pathlib import Path
import unittest
from uuid import UUID

from windows_profile import difference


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

    def test_scream_requires_one_matching_pair(self):
        def row(number, module):
            guid = UUID(int=number).bytes_le.hex()
            name = f"{{0.0.0.00000000}}.{{{UUID(int=module)}}}".encode().hex()
            return f"guid{guid},deschex=01,modulehex={name}\r\n".encode()

        base = b"ref\r\n"
        self.assertEqual(difference("dsound", base, row(1, 1)), difference("dsound", base, row(2, 2)))
        for bad in (row(1, 2), row(0, 0), base, row(1, 1) * 2):
            with self.assertRaises(ValueError):
                difference("dsound", base, bad)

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
