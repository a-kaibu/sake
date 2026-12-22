//! user32 の wsprintfA・wsprintfW (呼び出し元が引数を捨てる cdecl の、数の決まらない引数) と wvsprintfA (引数の列の番地を受け取る)。
//!
//! Windows 実機で測った書式 (guest/trialmisc.golden の printf.*、guest/wsprintfw.golden、整数の全ての組は guest/printfint.golden、
//! 出力の上限・`%p`・64 ビットは guest/printfend.golden、文字種を変える文字列は guest/printfset.golden)。書式は
//! `%` 印 幅 `.`精度 大きさ 種類 で、二つの関数は文字の単位 (バイトと UTF-16) と `t` の扱いだけが違う:
//! - 印は `-` と `#` の並び (順は問わない) の後に `0` の並び。`0` の後の `-` と `#` は書式でない文字。幅と精度は 32 ビットで回り込む。
//! - 大きさは `h`、`l`・`w`・`I`・`I32` (どれも 32 ビットで、文字は UTF-16)、`t`、`I64` のどれか一つ。
//! - 整数 (`%d`・`%i`・`%u`・`%x`・`%X`) と `%p` (大文字の 16 進、初めの精度は 8) は [`integer`]、文字列と文字は [`text`]。
//! - `%` の後の書式でない文字は、印・幅・精度・大きさを捨ててその文字だけを書く。途中で終わる書式は何も書かない。
//! - 出力は 1024 文字まで。返す値は書いた文字の数 (終わりの 0 を含めない) で、上限で止まるときは [`Stop`]。
//!
//! 測っていない形 (1252 の表に無い文字を A 版へ書く、932 で変換できない列のある文字列を W 版へ書く、精度が二バイトの `%c` を切る、-1 でない負の精度と `0`・`%p` の組) は
//! 扱わない使い方として止める。

use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::kernel32::codepage::{ansi, cp932::{Invalid, is_lead}, widen};
use crate::win::user32::{Encoding, User};
use crate::win::{Env, state};
use crate::win::api::At;
use kome::ProcessId;
use sake_cpu::Reg;

/// 書式で文字を書く関数。
pub static APIS: [Api; 3] = [
    api!(User32, "wsprintfA", wsprintf_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "wsprintfW", wsprintf_w, crate::win::api::FirstUse::CALLED),
    api!(User32, "wvsprintfA", wvsprintf_a),
];

/// 出力の文字の数の上限 (終わりの 0 を含めない)。
const LIMIT: usize = 1024;

/// 精度が無いときの値 (`.4294967295` と書いても同じになる)。
const NO_PRECISION: i32 = -1;

/// `%p` の、精度が無いときの桁の数。
const POINTER_DIGITS: i32 = 8;

/// 引数の大きさ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum Size {
    /// 書いていない。
    #[default]
    Plain,
    /// `h`。
    Short,
    /// `l`・`w`・`I`・`I32`。
    Long,
    /// `t`: 関数の文字種の文字。
    Native,
    /// `I64`。
    Quad,
}

/// 引数を読む書式の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum Kind {
    /// `%d`・`%i`。
    Signed,
    /// `%u`。
    Unsigned,
    /// `%x`。
    Lower,
    /// `%X`。
    Upper,
    /// `%p`。
    Pointer,
    /// `%s`。
    Text,
    /// `%S`。
    OtherText,
    /// `%c`。
    Character,
    /// `%C`。
    OtherCharacter,
}

/// 一つの書式の指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
struct Spec {
    /// `-`: 左に寄せる。
    left: bool,
    /// `#`: 16 進に `0x` を付ける。
    prefix: bool,
    /// `0`: 0 で埋める。
    zero: bool,
    /// 幅 (32 ビットで回り込む)。
    width: i32,
    /// 精度 (無ければ [`NO_PRECISION`])。
    precision: i32,
    /// 大きさ。
    size: Size,
}

/// 一つの書式を読んだ結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Piece {
    /// 引数を読む書式。
    Convert(Kind, Spec),
    /// 書式でない文字 (`%` の後のそれだけを書く)。
    Literal(u16),
    /// 途中で終わった (何も書かない)。
    Cut,
}

/// 書式 `format` (文字の単位の並び) の `at` の単位の ASCII の値。
///
/// # 契約
/// - 拒む: 書式の外か、ASCII でない単位なら `None`
/// - 後: その単位の [`ascii`]
///
/// 篩型で絞らない: 位置は書式の中の位置で、書式の長さまでの値をとる (外は `None`)
#[flux_rs::spec(fn(&[u16], usize) -> Option<u8>)]
fn letter(format: &[u16], at: usize) -> Option<u8> {
    format.get(at).copied().and_then(ascii)
}

/// 書式 `format` の `at` から並ぶ `-` と `#` を読む。
///
/// # 契約
/// - 後: `-` があるか、`#` があるか、並びの次の位置 @test(sake::guests printfint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置は書式の中の位置で、書式の長さまでの値をとる (外は無い)
#[flux_rs::spec(fn(&[u16], usize) -> (bool, bool, usize))]
fn marks(format: &[u16], mut at: usize) -> (bool, bool, usize) {
    let (mut left, mut prefix) = (false, false);
    loop {
        match letter(format, at) {
            Some(b'-') => left = true,
            Some(b'#') => prefix = true,
            _ => return (left, prefix, at),
        }
        at = at.saturating_add(1);
    }
}

/// 書式 `format` の `at` の数字を読む。
///
/// # 契約
/// - 後: `at` から続く数字の 10 進の値を 32 ビットで回り込ませた値 (数字が無ければ 0) と、その次の位置 @test(sake::guests printfend::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置は書式の中の位置で、書式の長さまでの値をとる (外は数字なし)
#[flux_rs::spec(fn(&[u16], usize) -> (i32, usize))]
fn number(format: &[u16], mut at: usize) -> (i32, usize) {
    let mut value = 0u32;
    while let Some(digit) = letter(format, at).filter(u8::is_ascii_digit) {
        value = value.wrapping_mul(10).wrapping_add(u32::from(digit.wrapping_sub(b'0')));
        at = at.saturating_add(1);
    }
    (value.cast_signed(), at)
}

/// 書式 `format` の `at` の大きさを読む。
///
/// # 契約
/// - 後: 一つの大きさ (無ければ `Plain`) と、その次の位置 @test(sake::guests printfend::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置は書式の中の位置で、書式の長さまでの値をとる (外は大きさなし)
#[flux_rs::spec(fn(&[u16], usize) -> (Size, usize))]
fn size(format: &[u16], at: usize) -> (Size, usize) {
    let next = at.saturating_add(1);
    match letter(format, at) {
        Some(b'h') => (Size::Short, next),
        Some(b'l' | b'w') => (Size::Long, next),
        Some(b't') => (Size::Native, next),
        Some(b'I') => {
            let after = next.saturating_add(1);
            match (letter(format, next), letter(format, after)) {
                (Some(b'6'), Some(b'4')) => (Size::Quad, after.saturating_add(1)),
                (Some(b'3'), Some(b'2')) => (Size::Long, after.saturating_add(1)),
                _ => (Size::Long, next),
            }
        }
        _ => (Size::Plain, at),
    }
}

/// 書式の `%` の後ろから、一つの書式を読む。
///
/// # 契約
/// - 後: 読んだ書式と、その次の位置 @test(sake::guests printfint::the_default_host_matches_windows) @test(sake::guests printfend::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置は書式の中の位置で、書式の長さまでの値をとる (外は `Cut`)
#[flux_rs::spec(fn(&[u16], usize) -> (Piece, usize))]
fn piece(format: &[u16], at: usize) -> (Piece, usize) {
    let (left, prefix, at) = marks(format, at);
    // `0` の並びの残りは幅の数字の上の桁として読む (値は変わらない)。
    let zero = letter(format, at) == Some(b'0');
    let (width, at) = number(format, at);
    let (precision, at) = if letter(format, at) == Some(b'.') { number(format, at.saturating_add(1)) } else { (NO_PRECISION, at) };
    let (size, at) = size(format, at);
    let Some(&unit) = format.get(at) else { return (Piece::Cut, at) };
    let kind = match ascii(unit) {
        Some(b'd' | b'i') => Kind::Signed,
        Some(b'u') => Kind::Unsigned,
        Some(b'x') => Kind::Lower,
        Some(b'X') => Kind::Upper,
        Some(b'p') => Kind::Pointer,
        Some(b's') => Kind::Text,
        Some(b'S') => Kind::OtherText,
        Some(b'c') => Kind::Character,
        Some(b'C') => Kind::OtherCharacter,
        _ => return (Piece::Literal(unit), at.saturating_add(1)),
    };
    (Piece::Convert(kind, Spec { left, prefix, zero, width, precision, size }), at.saturating_add(1))
}

/// 文字の単位 `unit` の ASCII の値。
///
/// # 契約
/// - 拒む: なし
/// - 後: 128 より小さければその値、他は `None` @kani(printf_units)
///
/// 篩型で絞らない: 単位はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u16) -> Option<u8>)]
const fn ascii(unit: u16) -> Option<u8> {
    let [low, high] = unit.to_le_bytes();
    if high == 0 && low < 128 { Some(low) } else { None }
}

/// 文字種 `encoding` の関数の、文字か文字列の引数の文字種。
///
/// # 契約
/// - 後: `h` はバイト、`l`・`w`・`I` は UTF-16、`t` の大文字は UTF-16、大きさの無い大文字は関数と違う方、他は関数と同じ @kani(printf_units) @test(sake::guests printfend::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類と大きさはどの組でも
#[flux_rs::spec(fn(Encoding, Size, bool) -> Encoding)]
const fn source(encoding: Encoding, size: Size, other: bool) -> Encoding {
    match (size, other, encoding) {
        (Size::Short, _, _) | (Size::Plain | Size::Native, false, Encoding::Ansi) | (Size::Plain, true, Encoding::Wide) => Encoding::Ansi,
        (Size::Long | Size::Quad, _, _) | (Size::Plain, true, Encoding::Ansi) | (Size::Native, true, _) | (Size::Plain | Size::Native, false, Encoding::Wide) => Encoding::Wide,
    }
}

/// 16 ビットの wsprintf の書式が読む引数の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Argument {
    /// `l` の付かない `%d`・`%i`。
    Signed,
    /// `l` の付かない `%u`・`%x`・`%X`・`%c`。
    Unsigned,
    /// `l` の付く数。
    Long,
    /// `%s`。
    Text,
}

/// 16 ビットの wsprintf の書式 `format` が読む引数の並び。
///
/// # 契約
/// - 拒む: 32 ビットの Windows で増えた字 (`w`・`t`・`I`・`p`・`S`・`C`) を使う書式と、`l` の付く文字か文字列があれば `None`
/// - 後: 引数を読む書式ごとに一つ、書いた順 @test(sake::win16 strings_are_copied_and_formatted) @test(sake::win16 later_formats_stop)
///
/// 篩型で絞らない: 書式はゲストのバイトで、u8 の全ての値をとる
#[flux_rs::spec(fn(&[u8]) -> Option<Vec<Argument>>)]
pub(in crate::win) fn arguments(format: &[u8]) -> Option<Vec<Argument>> {
    let units: Vec<u16> = format.iter().copied().map(u16::from).collect();
    let mut out = Vec::new();
    let mut at = 0usize;
    while let Some(&unit) = units.get(at) {
        at = at.saturating_add(1);
        if ascii(unit) != Some(b'%') {
            continue;
        }
        let (found, after) = piece(&units, at);
        if units.get(at..after)?.iter().any(|&unit| matches!(ascii(unit), Some(b'w' | b't' | b'I' | b'p' | b'S' | b'C'))) {
            return None;
        }
        at = after;
        let Piece::Convert(kind, spec) = found else { continue };
        out.push(match (kind, spec.size) {
            (Kind::Text | Kind::Character, Size::Long) => return None,
            (Kind::Text, _) => Argument::Text,
            (_, Size::Long) => Argument::Long,
            (Kind::Signed, _) => Argument::Signed,
            _ => Argument::Unsigned,
        });
    }
    Some(out)
}

/// 文字種 `source` の `%c` の引数 `value` の一単位。
///
/// # 契約
/// - 後: バイトなら下の 8 ビット、UTF-16 なら下の 16 ビット @kani(printf_units) @test(sake::guests printfset::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (切り取るだけ)
#[flux_rs::spec(fn(Encoding, u32) -> u16)]
const fn character(source: Encoding, value: u32) -> u16 {
    let [first, second, ..] = value.to_le_bytes();
    match source {
        Encoding::Ansi => u16::from_le_bytes([first, 0]),
        Encoding::Wide => u16::from_le_bytes([first, second]),
    }
}

/// `%d` の 32 ビットの引数 `value` を、文字種 `encoding` の関数が大きさ `size` で読んだ値。
///
/// # 契約
/// - 後: `h` と、A 版の `t` は下の 16 ビットの符号を広げた値、他はそのまま @kani(printf_units) @test(sake::guests printfend::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (切り取るだけ)
#[flux_rs::spec(fn(Encoding, Size, u32) -> i32)]
const fn signed(encoding: Encoding, size: Size, value: u32) -> i32 {
    match (size, encoding) {
        (Size::Short, _) | (Size::Native, Encoding::Ansi) => {
            let [first, second, ..] = value.to_le_bytes();
            // 下の 16 ビットの符号を上へ広げる。
            let high = if second >= 0x80 { 0xFF } else { 0 };
            i32::from_le_bytes([first, second, high, high])
        }
        (Size::Plain | Size::Long | Size::Quad, _) | (Size::Native, Encoding::Wide) => value.cast_signed(),
    }
}

/// `count` が正なら その数、他は 0。
///
/// # 契約
/// - 後: 負なら 0、他は同じ値 @kani(printf_fill_and_refusal)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(i32) -> usize)]
fn positive(count: i32) -> usize {
    crate::guest::host_len(count.max(0).unsigned_abs())
}

/// 整数に足す文字の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Padding {
    /// 精度に合わせる 0。
    zeros: usize,
    /// 幅に合わせる空白か 0。
    fill: usize,
}

/// `digits` 桁の整数を、精度と幅に合わせて足す文字の数。`#` の `0x` は幅に数えない。
///
/// # 契約
/// - 後: 精度から桁の数を引いた数の 0 と、幅から桁・その 0・`-` を引いた数の詰める文字 (どちらも負なら 0。32 ビットで回り込む) @kani(printf_fill_and_refusal) @test(sake::guests printfint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 幅と精度はどの値でも (回り込む引き算だけ)
#[flux_rs::spec(fn(i32, i32, i32, bool) -> Padding)]
fn padding(width: i32, precision: i32, digits: i32, negative: bool) -> Padding {
    let zeros = precision.wrapping_sub(digits);
    let width = width.wrapping_sub(digits).wrapping_sub(zeros.max(0)).wrapping_sub(i32::from(negative));
    Padding { zeros: positive(zeros), fill: positive(width) }
}

/// 出力が途中で止まったときの、終わりの 0 の位置と返す数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stop {
    /// 終わりの 0 を書く位置。
    end: usize,
    /// 返す文字の数。
    count: usize,
}

/// 書いている途中の出力。
#[derive(Debug, Default)]
struct Page {
    /// 前から順に書いた文字の単位 (いつも [`LIMIT`] 以下)。
    units: Vec<u16>,
}

/// 書いた出力。
struct Written {
    /// ゲストへ書く単位 (終わりの 0 と、数字の途中で止まったときの その後ろに残る数字を含む)。
    units: Vec<u16>,
    /// 返す文字の数。
    count: usize,
}

impl Page {
    /// あと書ける文字の数。
    ///
    /// # 契約
    /// - 後: 上限までの残り
    ///
    /// 篩型で絞らない: 長さは上限以下 (型の外の不変条件)
    #[flux_rs::spec(fn(&Self) -> usize)]
    const fn room(&self) -> usize {
        LIMIT.saturating_sub(self.units.len())
    }

    /// 並び `units` を書く。
    ///
    /// # 契約
    /// - 拒む: 上限に収まらなければ、収まる分を書いて `Stop` (終わりの 0 も返す数も上限)
    /// - 後: 全てを書いた @test(sake::guests printfend::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 収まる分を書く
    ///
    /// 篩型で絞らない: 単位は文字の値で、u16 の全ての値をとる
    #[flux_rs::spec(fn(&mut Self, &[u16]) -> Result<(), Stop>)]
    fn put(&mut self, units: &[u16]) -> Result<(), Stop> {
        let room = self.room();
        if let Some((written, [_, ..])) = units.split_at_checked(room) {
            self.units.extend_from_slice(written);
            return Err(Stop { end: LIMIT, count: LIMIT });
        }
        self.units.extend_from_slice(units);
        Ok(())
    }

    /// 単位 `unit` を `count` 個書く。
    ///
    /// # 契約
    /// - 拒む: 上限に収まらなければ、収まる分を書いて `Stop` (終わりの 0 も返す数も上限)
    /// - 後: 全てを書いた @test(sake::guests printfend::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 収まる分を書く
    ///
    /// 篩型で絞らない: 数は幅で、2^31 近くにもなる (上限で切る)
    #[flux_rs::spec(fn(&mut Self, u16, usize) -> Result<(), Stop>)]
    fn repeat(&mut self, unit: u16, count: usize) -> Result<(), Stop> {
        let room = self.room();
        self.units.extend(std::iter::repeat_n(unit, count.min(room)));
        if count > room { Err(Stop { end: LIMIT, count: LIMIT }) } else { Ok(()) }
    }

    /// 整数の数字 `digits` (下の桁から) を、`mark` (符号か `0x`、下の桁に続く順) と詰める文字を付けて書く。
    ///
    /// Windows は下の桁から書いて最後に裏返すので、途中で上限に当たると裏返す前の並びが残る。数字だけで残りを使い切ると、
    /// その数字の始めに終わりの 0 を書く (後ろの数字は残る)。
    ///
    /// # 契約
    /// - 拒む: 上限に当たれば `Stop` @test(sake::guests printfend::the_default_host_matches_windows)
    /// - 後: 詰めた整数を書いた @test(sake::guests printfint::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 上限までの、裏返す前の並び
    ///
    /// 篩型で絞らない: 数字は文字の値で、数はどの値でも
    #[flux_rs::sig(fn(&mut Self, Spec, &[u16], &[u16], Padding) -> Result<(), Stop>)]
    fn integer(&mut self, spec: Spec, digits: &[u16], mark: &[u16], padding: Padding) -> Result<(), Stop> {
        let start = self.units.len();
        if let Some(kept) = digits.get(..self.room()) {
            self.put(kept)?;
            return Err(Stop { end: start, count: LIMIT });
        }
        let Padding { zeros, fill } = padding;
        self.put(digits)?;
        self.repeat(u16::from(b'0'), zeros)?;
        if spec.zero && !spec.left {
            self.repeat(u16::from(b'0'), fill)?;
            self.put(mark)?;
        } else {
            self.put(mark)?;
            if !spec.left {
                self.repeat(u16::from(b' '), fill)?;
            }
        }
        if let Some(written) = self.units.get_mut(start..) {
            written.reverse();
        }
        if spec.left { self.repeat(u16::from(b' '), fill) } else { Ok(()) }
    }

    /// 文字の並び `text` を幅に合わせて書く。`converted` は文字種を変えた並び。
    ///
    /// 文字種を変えるときは、詰めた長さが残りより短くなければ何も書かずにそこで終わり、返す数もそこまでの数になる。
    ///
    /// # 契約
    /// - 拒む: 上限に当たるか、変えた並びが収まらなければ `Stop` @test(sake::guests printfset::the_default_host_matches_windows)
    /// - 後: 詰めた並びを書いた。詰める文字は `0` の印があれば左寄せでも 0 @test(sake::guests printfend::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 収まる分を書く
    ///
    /// 篩型で絞らない: 単位は文字の値で、u16 の全ての値をとる
    #[flux_rs::sig(fn(&mut Self, Spec, &[u16], bool) -> Result<Result<(), Stop>, End>)]
    fn text(&mut self, spec: Spec, text: &[u16], converted: bool) -> Result<Result<(), Stop>, End> {
        let length = i32::try_from(text.len()).map_err(|_| state("文字の並びの長さ"))?;
        let fill = positive(spec.width.wrapping_sub(length));
        let start = self.units.len();
        if converted && text.len().saturating_add(fill) >= self.room() {
            return Ok(Err(Stop { end: start, count: start }));
        }
        let filler = u16::from(if spec.zero { b'0' } else { b' ' });
        Ok(if spec.left {
            self.put(text).and_then(|()| self.repeat(filler, fill))
        } else {
            self.repeat(filler, fill).and_then(|()| self.put(text))
        })
    }

    /// 書き終わった出力。`stopped` は途中で止まった所。
    ///
    /// # 契約
    /// - 後: 終わりの 0 を置いた単位と、返す文字の数 @test(sake::guests printfend::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置は書いた単位の数以下 (型の外の不変条件)
    #[flux_rs::spec(fn(Self, Option<Stop>) -> Written)]
    fn finish(self, stopped: Option<Stop>) -> Written {
        let mut units = self.units;
        let Stop { end, count } = stopped.unwrap_or(Stop { end: units.len(), count: units.len() });
        match units.get_mut(end) {
            Some(unit) => *unit = 0,
            None => units.push(0),
        }
        Written { units, count }
    }
}

/// 精度 `precision` と、`0` の印 `zero`、`%p` かどうか `pointer` の組は測っていないか。
///
/// # 契約
/// - 後: -1 より小さい精度に、`0` の印か `%p` が付く組だけ @kani(printf_fill_and_refusal)
///
/// 篩型で絞らない: 精度はどの値でも (比べるだけ)
#[flux_rs::spec(fn(i32, bool, bool) -> bool)]
const fn refused(precision: i32, zero: bool, pointer: bool) -> bool {
    precision < NO_PRECISION && (zero || pointer)
}

/// 整数の書式を書く。`value` は [`signed`] か零で広げた引数。
///
/// # 契約
/// - 拒む: -1 でない負の精度と、`0` か `%p` の組は `Unsupported`。上限に当たれば `Stop`
/// - 後: 種類の進数の数字を指定で詰めて書く @test(sake::guests printfint::the_default_host_matches_windows) @test(sake::guests printfend::the_default_host_matches_windows)
/// - 変える: page
/// - 失敗: 変えうる page — 上限までを書く
///
/// 篩型で絞らない: 値はゲストの引数で、64 ビットの全ての値をとる
#[flux_rs::sig(fn(&str, &mut Page, Kind, Spec, (bool, u64)) -> Result<Result<(), Stop>, End>)]
fn integer(api: &'static str, page: &mut Page, kind: Kind, spec: Spec, (negative, magnitude): (bool, u64)) -> Result<Result<(), Stop>, End> {
    let pointer = kind == Kind::Pointer;
    if refused(spec.precision, spec.zero, pointer) {
        return Err(unsupported(api, User32Case::PrintfUnmeasuredFormat));
    }
    let precision = if pointer && spec.precision == NO_PRECISION { POINTER_DIGITS } else { spec.precision };
    // 精度があれば `0` の印は効かない。
    let spec = Spec { zero: spec.zero && precision == NO_PRECISION, ..spec };
    let (digits, mark): (String, [Option<u8>; 2]) = match kind {
        Kind::Lower => (format!("{magnitude:x}"), if spec.prefix { [Some(b'x'), Some(b'0')] } else { [None; 2] }),
        Kind::Upper | Kind::Pointer => (format!("{magnitude:X}"), if spec.prefix { [Some(b'X'), Some(b'0')] } else { [None; 2] }),
        Kind::Signed | Kind::Unsigned => (magnitude.to_string(), [negative.then_some(b'-'), None]),
        Kind::Text | Kind::OtherText | Kind::Character | Kind::OtherCharacter => return Err(state("整数の書式でない種類")),
    };
    let digits: Vec<u16> = digits.bytes().rev().map(u16::from).collect();
    let mark: Vec<u16> = mark.into_iter().flatten().map(u16::from).collect();
    let length = i32::try_from(digits.len()).map_err(|_| state("整数の桁の数"))?;
    Ok(page.integer(spec, &digits, &mark, padding(spec.width, precision, length, negative)))
}

/// 呼び出し元のスタックに積まれた引数を順に読むもの。
struct Stack<'c, 'e> {
    /// 呼んだ関数の名前。
    api: &'static str,
    /// 書式と出力の文字種。
    encoding: Encoding,
    /// 文字種を変えるときの ANSI のコードページ。
    code_page: CodePage,
    /// 呼び出したプロセス。
    process: ProcessId,
    /// ゲストのメモリ。
    env: &'c mut Env<'e>,
    /// 次の引数の番地。
    slot: Va,
    /// 呼び出した位置 (アクセス違反の例外を上げる位置)。
    at: At,
}

impl Stack<'_, '_> {
    /// 次の引数を読む。
    ///
    /// # 契約
    /// - 拒む: 止める失敗は `End`
    /// - 後: 読めれば値で、次の引数へ進む。読めなければアクセス違反の例外の答え
    /// - 変える: self
    /// - 失敗: 変えうる self — 読むときの写しの状態だけ
    ///
    /// 篩型で絞らない: 引数はゲストの値で、u32 の全ての値をとる
    #[flux_rs::sig(fn(&mut Self) -> Result<Result<u32, Reply>, End>)]
    fn word(&mut self) -> Result<Result<u32, Reply>, End> {
        let word = abi::read_value::<u32>(self.process, self.env, self.slot).or_raise(self.at)?;
        self.slot = self.slot.wrapping_add(4);
        Ok(word)
    }

    /// `pointer` の 0 で終わる、文字種 `source` の文字列を、文字の単位の並びで読む (精度が短くても終わりの 0 まで読む)。
    ///
    /// # 契約
    /// - 拒む: 止める失敗は `End`
    /// - 後: 読めれば文字列、終わりの 0 までのどこかが読めなければアクセス違反の例外の答え @test(sake::guests printfset::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読むときの写しの状態だけ
    ///
    /// 篩型で絞らない: 文字はゲストのメモリの値で、u16 の全ての値をとる
    #[flux_rs::sig(fn(&mut Self, Encoding, Va) -> Result<Result<Vec<u16>, Reply>, End>)]
    fn text(&mut self, source: Encoding, pointer: Va) -> Result<Result<Vec<u16>, Reply>, End> {
        let read = match source {
            Encoding::Ansi => abi::read_c_string(self.process, self.env, pointer, usize::MAX)
                .or_raise(self.at)?
                .map(|text| text.map(|bytes| bytes.into_iter().map(u16::from).collect())),
            Encoding::Wide => abi::read_wide(self.process, self.env, pointer, usize::MAX).or_raise(self.at)?.map(|text| text.map(|text| text.units().to_vec())),
        };
        match read {
            Ok(Some(text)) => Ok(Ok(text)),
            Ok(None) => Err(state("終わりの無い文字列")),
            Err(reply) => Ok(Err(reply)),
        }
    }

    /// 文字種 `source` の並び `units` を、出力の文字種の並びにする。`single` は `%c` の一単位。
    ///
    /// # 契約
    /// - 拒む: 1252 の表に無い文字をバイトにするか、932 で変換できない列のある文字列を UTF-16 にするなら `Unsupported`
    /// - 後: 同じ文字種ならそのまま、違えば ANSI のコードページで変えた並び。932 の先行バイト一つだけの `%c` は 0 @test(sake::guests printfset::the_default_host_matches_windows) @test(sake::guests printfset_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 単位は文字の値で、u16 の全ての値をとる
    #[flux_rs::sig(fn(&Self, Encoding, Vec<u16>, bool) -> Result<Vec<u16>, End>)]
    fn converted(&self, source: Encoding, units: Vec<u16>, single: bool) -> Result<Vec<u16>, End> {
        match (source, self.encoding) {
            (Encoding::Ansi, Encoding::Ansi) | (Encoding::Wide, Encoding::Wide) => Ok(units),
            (Encoding::Wide, Encoding::Ansi) => {
                let bytes = ansi(&units, self.code_page).ok_or(unsupported(self.api, User32Case::PrintfUnmeasuredFormat))?;
                Ok(bytes.into_iter().map(u16::from).collect())
            }
            (Encoding::Ansi, Encoding::Wide) => {
                let bytes: Vec<u8> = units.iter().map(|unit| unit.to_le_bytes()).map(|[low, _]| low).collect();
                if single && self.code_page == CodePage::Japanese && bytes.first().is_some_and(|byte| is_lead(*byte)) {
                    return Ok(vec![0]);
                }
                let invalid = if single { Invalid::Replace } else { Invalid::Fail };
                widen(&bytes, self.code_page, invalid).ok_or(unsupported(self.api, User32Case::PrintfUnmeasuredFormat))
            }
        }
    }

    /// 書式 `kind`・`spec` の引数を読んで、`page` へ書く。
    ///
    /// # 契約
    /// - 拒む: [`integer`] と [`Stack::converted`] の拒むもの、精度が二バイトの `%c` を切る組は `Unsupported`
    /// - 後: 引数を書いたか、上限に当たった `Stop`。引数か文字列が読めなければアクセス違反の例外の答え @test(sake::guests printfend::the_default_host_matches_windows) @test(sake::guests printfset::the_default_host_matches_windows)
    /// - 変える: self, page
    /// - 失敗: 変えうる self, page — 書く途中で止まる
    #[flux_rs::sig(fn(&mut Self, &mut Page, Kind, Spec) -> Result<Result<Result<(), Stop>, Reply>, End>)]
    fn convert(&mut self, page: &mut Page, kind: Kind, spec: Spec) -> Result<Result<Result<(), Stop>, Reply>, End> {
        let value = match self.word()? {
            Ok(value) => value,
            Err(reply) => return Ok(Err(reply)),
        };
        let (other, single) = match kind {
            Kind::Signed | Kind::Unsigned | Kind::Lower | Kind::Upper if spec.size == Size::Quad => {
                let high = match self.word()? {
                    Ok(high) => high,
                    Err(reply) => return Ok(Err(reply)),
                };
                let value = u64::from(value) | u64::from(high) << 32;
                let long = value.cast_signed();
                let number = if kind == Kind::Signed { (long < 0, long.unsigned_abs()) } else { (false, value) };
                return integer(self.api, page, kind, spec, number).map(Ok);
            }
            Kind::Signed => {
                let value = signed(self.encoding, spec.size, value);
                return integer(self.api, page, kind, spec, (value < 0, u64::from(value.unsigned_abs()))).map(Ok);
            }
            Kind::Unsigned | Kind::Lower | Kind::Upper | Kind::Pointer => return integer(self.api, page, kind, spec, (false, u64::from(value))).map(Ok),
            Kind::Text => (false, false),
            Kind::OtherText => (true, false),
            Kind::Character => (false, true),
            Kind::OtherCharacter => (true, true),
        };
        let source = source(self.encoding, spec.size, other);
        let units = if single {
            vec![character(source, value)]
        } else if value == 0 {
            Vec::new()
        } else {
            match self.text(source, Va::new(value))? {
                Ok(units) => units,
                Err(reply) => return Ok(Err(reply)),
            }
        };
        let mut units = self.converted(source, units, single)?;
        // 負の精度は無いのと同じ。
        if let Ok(precision) = usize::try_from(spec.precision) {
            if single && precision != 0 && precision < units.len() {
                return Err(unsupported(self.api, User32Case::PrintfUnmeasuredFormat));
            }
            units.truncate(precision);
        }
        page.text(spec, &units, source != self.encoding).map(Ok)
    }
}

/// `format` を `stack` の引数で書く。
///
/// # 契約
/// - 拒む: [`Stack::convert`] の拒むもの
/// - 後: 書いた出力 (上限に当たればそこまで)。引数か文字列が読めなければアクセス違反の例外の答え @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests wsprintfw::the_default_host_matches_windows) @test(sake::guests printfend::the_default_host_matches_windows)
/// - 変える: stack
/// - 失敗: 変えうる stack — 読む途中で止まる
///
/// 篩型で絞らない: 書式と出力はゲストの文字の単位で、u16 の全ての値をとる
#[flux_rs::sig(fn(&[u16], &mut Stack) -> Result<Result<Written, Reply>, End>)]
fn render(format: &[u16], stack: &mut Stack<'_, '_>) -> Result<Result<Written, Reply>, End> {
    let mut page = Page::default();
    let mut at = 0usize;
    while let Some(&unit) = format.get(at) {
        at = at.saturating_add(1);
        let found = if unit == u16::from(b'%') {
            let (found, after) = piece(format, at);
            at = after;
            found
        } else {
            Piece::Literal(unit)
        };
        let step = match found {
            Piece::Literal(unit) => page.repeat(unit, 1),
            Piece::Cut => Ok(()),
            Piece::Convert(kind, spec) => match stack.convert(&mut page, kind, spec)? {
                Ok(step) => step,
                Err(reply) => return Ok(Err(reply)),
            },
        };
        if let Err(stop) = step {
            return Ok(Ok(page.finish(Some(stop))));
        }
    }
    Ok(Ok(page.finish(None)))
}

/// `wsprintf(出力, 書式, ...)` の A 版と W 版。引数はスタックの戻り先の後ろから読む (呼び出し元が捨てる)。
///
/// # 契約
/// - 拒む: [`write`] の拒むもの
/// - 後: [`write`] と同じ @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests wsprintfw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn wsprintf(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding) -> Result<Reply, End> {
    let at = ctx.at();
    let process = ctx.process();
    let esp = ctx.core().threads.get(&ctx.thread()).ok_or(state("スレッドの状態が無い"))?.cpu.reg(Reg::Esp);
    let [buffer, format] = match abi::read_value::<[u32; 2]>(process, ctx.env(), Va::new(esp).wrapping_add(4)).or_raise(at)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    write(ctx, (encoding.pick("wsprintfA", "wsprintfW"), encoding), (Va::new(buffer), Va::new(format), Va::new(esp).wrapping_add(12)))
}

/// `wvsprintfA(出力, 書式, 引数の列)`。引数は `arguments` から順に並ぶ 32 ビットの語。
///
/// # 契約
/// - 拒む: [`write`] の拒むもの
/// - 後: [`write`] と同じ @test(sake::guests wvsprintf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Va, Va)) -> Result<Reply, End>)]
fn wvsprintf_a(ctx: &mut Ctx<'_, '_, User>, (buffer, format, arguments): (Va, Va, Va)) -> Result<Reply, End> {
    write(ctx, ("wvsprintfA", Encoding::Ansi), (buffer, format, arguments))
}

/// 文字種 `encoding` の関数 `api` の書式の書き出し: `format` を `arguments` から並ぶ引数で `buffer` へ書く。
///
/// # 契約
/// - 拒む: [`render`] の拒む書式。出力・書式・引数・文字列のどれかが読めないか書けなければアクセス違反の例外
/// - 後: 書いた文字と終わりの 0 を出力へ書き、文字の数を返す。最後のエラーは変えない @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests wsprintfw::the_default_host_matches_windows) @test(sake::guests wvsprintf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<User>, (&str, Encoding), (Va, Va, Va)) -> Result<Reply, End>)]
fn write(ctx: &mut Ctx<'_, '_, User>, (api, encoding): (&'static str, Encoding), (buffer, format, arguments): (Va, Va, Va)) -> Result<Reply, End> {
    let at = ctx.at();
    let process = ctx.process();
    let code_page = ctx.core().code_page;
    let mut stack = Stack { api, encoding, code_page, process, env: ctx.env(), slot: arguments, at };
    let format = match stack.text(encoding, format)? {
        Ok(format) => format,
        Err(reply) => return Ok(reply),
    };
    let Written { units, count } = match render(&format, &mut stack)? {
        Ok(written) => written,
        Err(reply) => return Ok(reply),
    };
    let count = u32::try_from(count).map_err(|_| state("書いた文字の数"))?;
    let bytes: Vec<u8> = match encoding {
        // A 版の単位はどれも 1 バイトの値 (書式・文字列・`%c` のバイトと ASCII)。
        Encoding::Ansi => units.iter().map(|unit| unit.to_le_bytes()).map(|[low, _]| low).collect(),
        Encoding::Wide => units.iter().flat_map(|unit| unit.to_le_bytes()).collect(),
    };
    match abi::write_bytes(process, ctx.env(), buffer, &bytes).or_raise(at)? {
        Ok(()) => Ok(Reply::Return(count)),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: [`wsprintf`] の拒む書式なら `End`
/// - 後: A 版の [`wsprintf`] @test(sake::guests trialmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`wsprintf`] と同じ
fn wsprintf_a(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    wsprintf(ctx, Encoding::Ansi)
}

/// # 契約
/// - 拒む: [`wsprintf`] の拒む書式なら `End`
/// - 後: W 版の [`wsprintf`] @test(sake::guests wsprintfw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`wsprintf`] と同じ
fn wsprintf_w(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    wsprintf(ctx, Encoding::Wide)
}

#[cfg(kani)]
mod proofs;
