//! wsprintf の書式の読み方。引数を書く側 (32 ビットの user32) と、引数の幅を知るために読むだけの側 (16 ビットの user) が使う。
//!
//! 書式は `%` 印 幅 `.`精度 大きさ 種類。読んだ後の user32 の書き出しは [`calls`]。

pub mod calls;
mod page;
mod render;
#[cfg(kani)]
mod proofs;

/// 精度が無いときの値 (`.4294967295` と書いても同じになる)。
pub const NO_PRECISION: i32 = -1;

/// 引数の大きさ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Size {
    /// 書いていない。
    #[default]
    Plain,
    /// `h`。
    Short,
    /// `l`・`w`・`I32`。
    Long,
    /// `I`: 番地の幅の整数。文字と文字列では `l` と同じ。
    Pointer,
    /// `t`: 関数の文字種の文字。
    Native,
    /// `I64`。
    Quad,
}

/// 引数を読む書式の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Kind {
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
pub struct Spec {
    /// `-`: 左に寄せる。
    pub left: bool,
    /// `#`: 16 進に `0x` を付ける。
    pub prefix: bool,
    /// `0`: 0 で埋める。
    pub zero: bool,
    /// 幅 (32 ビットで回り込む)。
    pub width: i32,
    /// 精度 (無ければ [`NO_PRECISION`])。
    pub precision: i32,
    /// 大きさ。
    pub size: Size,
}

/// 一つの書式を読んだ結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    /// 引数を読む書式。
    Convert(Kind, Spec),
    /// 書式でない文字 (`%` の後のそれだけを書く)。
    Literal(u16),
    /// 途中で終わった (何も書かない)。
    Cut,
}

/// 書式 `format` (文字の単位の並び) の `at` の単位の ASCII の値。
fn letter(format: &[u16], at: usize) -> Option<u8> {
    format.get(at).copied().and_then(ascii)
}

/// 書式 `format` の `at` から並ぶ `-` と `#` を読む。
///
/// # 契約
/// - 後: `-` があるか、`#` があるか、並びの次の位置 @test(sake::guests printfint::the_default_host_matches_windows)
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
                _ => (Size::Pointer, next),
            }
        }
        _ => (Size::Plain, at),
    }
}

/// 書式の `%` の後ろから、一つの書式を読む。
///
/// # 契約
/// - 後: 読んだ書式と、その次の位置 @test(sake::guests printfint::the_default_host_matches_windows) @test(sake::guests printfend::the_default_host_matches_windows)
#[must_use]
pub fn piece(format: &[u16], at: usize) -> (Piece, usize) {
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
/// - 後: 128 より小さければその値、他は `None` @kani(printf_units)
#[must_use]
pub const fn ascii(unit: u16) -> Option<u8> {
    let [low, high] = unit.to_le_bytes();
    if high == 0 && low < 128 { Some(low) } else { None }
}

/// 16 ビットの wsprintf の書式が読む引数の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Argument {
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
pub fn arguments(format: &[u8]) -> Option<Vec<Argument>> {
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
            (Kind::Text | Kind::Character, Size::Long | Size::Pointer) => return None,
            (Kind::Text, _) => Argument::Text,
            (_, Size::Long | Size::Pointer) => Argument::Long,
            (Kind::Signed, _) => Argument::Signed,
            _ => Argument::Unsigned,
        });
    }
    Some(out)
}

/// 整数の幅と精度と桁の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Digits {
    /// 幅。
    pub width: i32,
    /// 精度。
    pub precision: i32,
    /// 桁の数。
    pub digits: i32,
}

/// 整数に足りない文字の数 (負なら足りている)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortfall {
    /// 精度に足りない 0。
    pub zeros: i32,
    /// 幅に足りない文字。
    pub fill: i32,
}

/// 整数を精度と幅に合わせるのに足りない文字の数。`#` の `0x` は幅に数えない。
///
/// # 契約
/// - 後: 0 は精度から桁の数を引いた数、詰める文字は幅から桁・その 0 (負なら 0)・`-` を引いた数 (32 ビットで回り込む) @test(shortfalls_add_up_to_the_width) @kani(printf_fill_and_refusal) @test(sake::guests printfint::the_default_host_matches_windows)
#[must_use]
pub const fn shortfall(Digits { width, precision, digits }: Digits, negative: bool) -> Shortfall {
    let zeros = precision.wrapping_sub(digits);
    let written = if zeros > 0 { zeros } else { 0 };
    let sign: i32 = if negative { 1 } else { 0 };
    Shortfall { zeros, fill: width.wrapping_sub(digits).wrapping_sub(written).wrapping_sub(sign) }
}

/// 幅 `width` の欄の、長さ `length` の並びに足りない文字の数。
///
/// # 契約
/// - 後: 幅と長さの差 (32 ビットで回り込む) @test(shortfalls_add_up_to_the_width)
#[must_use]
pub const fn short_of(Spec { width, .. }: Spec, length: i32) -> i32 {
    width.wrapping_sub(length)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Argument, arguments, ascii};

    proptest! {
        /// 書式の引数は、幅や精度や間の文字によらず、書いた順に一つずつになる。`%%` は引数を読まない。32 ビットで増えた字を
        /// 使う書式は断る。
        #[test]
        fn a_format_reads_its_arguments_in_order(pieces in prop::collection::vec((0usize..8, "[-#]?0?[0-9]{0,2}(\\.[0-9])?", "[a-z ]{0,3}"), 0..6), later in prop::sample::select(vec!["%w", "%tc", "%I64d", "%p", "%S", "%C", "%lc", "%ls"])) {
            let kinds = [("d", Argument::Signed), ("i", Argument::Signed), ("u", Argument::Unsigned), ("x", Argument::Unsigned), ("c", Argument::Unsigned), ("ld", Argument::Long), ("lX", Argument::Long), ("s", Argument::Text)];
            let mut format = String::from("%%");
            let mut expected = Vec::new();
            for (at, width, after) in &pieces {
                let (kind, argument) = kinds[*at];
                format.push_str(&format!("%{width}{kind}{after}"));
                expected.push(argument);
            }
            prop_assert_eq!(arguments(format.as_bytes()), Some(expected));
            prop_assert_eq!(arguments(format!("{format}{later}").as_bytes()), None);
        }

        /// ASCII の値は、ASCII の文字だけが持つ。
        #[test]
        fn only_ascii_units_have_an_ascii_value(unit in prop_oneof![0u16..0x200, any::<u16>()]) {
            prop_assert_eq!(ascii(unit), u8::try_from(unit).ok().filter(u8::is_ascii));
        }
    }

    proptest! {
        #[test]
        fn shortfalls_add_up_to_the_width(width in 0i32..100, precision in -1i32..100, digits in 1i32..20, negative: bool) {
            let got = super::shortfall(super::Digits { width, precision, digits }, negative);
            prop_assert_eq!(got.zeros, precision.saturating_sub(digits));
            let used = digits.saturating_add(got.zeros.max(0)).saturating_add(i32::from(negative));
            prop_assert_eq!(got.fill, width.saturating_sub(used));
            let spec = super::Spec { left: false, prefix: false, zero: false, width, precision, size: super::Size::Plain };
            prop_assert_eq!(super::short_of(spec, digits), width.saturating_sub(digits));
        }
    }
}
