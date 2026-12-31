//! 設定の構造体の三つの形: `struct termios`、`struct termios2`、古い `struct termio`。

use sake_num::{Absent, OrAbsent as _};
use sake_tty_core::{Termios, TERMIOS_SIZE};

/// 設定の構造体の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// `struct termios` (36 バイト)。
    Termios,
    /// `struct termios2` (速さの欄を持つ 44 バイト)。
    Termios2,
    /// `struct termio` (16 ビットの旗と 8 つの字の 18 バイト)。
    Termio,
}

impl Layout {
    /// 構造体の大きさ。
    #[must_use]
    #[flux_rs::spec(fn(Self) -> usize{length: length <= 44})]
    pub const fn size(self) -> usize {
        match self {
            Layout::Termios => TERMIOS_SIZE,
            Layout::Termios2 => 44,
            Layout::Termio => 18,
        }
    }
}

/// 設定を替える時。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// すぐ (`TCSANOW`)。
    Now,
    /// 出力を届けてから (`TCSADRAIN`。疑似端末の出力は書いた時に届いている)。
    Drained,
    /// 読んでいない入力を捨ててから (`TCSAFLUSH`)。
    Flushed,
}

/// `c_cflag` の速さの欄 (`CBAUD`) の番号ごとの速さ。
const SPEEDS: [(u32, u32); 31] = [
    (0, 0), (1, 50), (2, 75), (3, 110), (4, 134), (5, 150), (6, 200), (7, 300), (8, 600), (9, 1200), (10, 1800), (11, 2400), (12, 4800), (13, 9600), (14, 19200), (15, 38400),
    (0o10001, 57_600), (0o10002, 115_200), (0o10003, 230_400), (0o10004, 460_800), (0o10005, 500_000), (0o10006, 576_000), (0o10007, 921_600), (0o10010, 1_000_000), (0o10011, 1_152_000),
    (0o10012, 1_500_000), (0o10013, 2_000_000), (0o10014, 2_500_000), (0o10015, 3_000_000), (0o10016, 3_500_000), (0o10017, 4_000_000),
];
/// `CBAUD` と、欄の値でなく `c_ispeed`・`c_ospeed` の速さを使う `BOTHER`。
const CBAUD: u32 = 0o10017;
const BOTHER: u32 = 0o10000;

/// `struct termios` の `c_cflag`。
fn control_flags(settings: &Termios) -> u32 {
    let bytes = settings.bytes();
    let mut word = [0; 4];
    for (out, byte) in word.iter_mut().zip(bytes.iter().skip(8)) {
        *out = *byte;
    }
    u32::from_le_bytes(word)
}

/// `c_cflag` の速さ。表に無い欄 (`BOTHER`) は `None`。
pub(super) fn speed(flags: u32) -> Option<u32> {
    SPEEDS.iter().find(|(code, _)| *code == flags & CBAUD).map(|&(_, speed)| speed)
}

/// `struct termios2` の並び。
pub(super) fn extended(settings: &Termios) -> Vec<u8> {
    let speed = speed(control_flags(settings)).absent(Absent::NotFound, 0).to_le_bytes();
    [&settings.bytes()[..], &speed, &speed].concat()
}

/// `struct termios2` を読む。速さの欄は `c_cflag` の番号で表せる値を使う。`BOTHER` は表に無いので持たない。
pub(super) fn read_extended(given: &[u8]) -> Option<Termios> {
    let settings = given.first_chunk::<TERMIOS_SIZE>().map(Termios::read)?;
    let flags = control_flags(&settings);
    if flags & CBAUD != BOTHER {
        return Some(settings);
    }
    let asked = u32::from_le_bytes(*given.get(TERMIOS_SIZE.checked_add(4)?..)?.first_chunk::<4>()?);
    let code = SPEEDS.iter().find(|(_, speed)| *speed == asked).map(|&(code, _)| code)?;
    let mut bytes = settings.bytes();
    for (out, byte) in bytes.iter_mut().skip(8).zip(((flags & !CBAUD) | code).to_le_bytes()) {
        *out = byte;
    }
    Some(Termios::read(&bytes))
}

/// `struct termio` の並び: 旗の下の 16 ビット、行の扱い、始めの 8 字。
pub(super) fn classic(settings: &Termios) -> Vec<u8> {
    let bytes = settings.bytes();
    let mut out = Vec::with_capacity(18);
    for flags in bytes.chunks(4).take(4) {
        out.extend(flags.iter().take(2));
    }
    out.extend(bytes.iter().skip(16).take(1));
    out.extend(bytes.iter().skip(17).take(8));
    out.push(0);
    out
}

/// `struct termio` を読む。旗の上の 16 ビットと残りの字は `before` のまま。
pub(super) fn read_classic(before: &Termios, given: &[u8]) -> Option<Termios> {
    let given = given.first_chunk::<18>()?;
    let mut bytes = before.bytes();
    let (flags, rest) = given.split_first_chunk::<8>()?;
    for (place, value) in bytes.chunks_mut(4).zip(flags.chunks(2)) {
        for (out, byte) in place.iter_mut().zip(value) {
            *out = *byte;
        }
    }
    for (out, byte) in bytes.iter_mut().skip(16).zip(rest.iter().take(9)) {
        *out = *byte;
    }
    Some(Termios::read(&bytes))
}
