//! wsprintf の引数の読み込みと書式の書き出し。

use sake_core::end::{Broken, Case};
use sake_kernel32_core::codepage::cp932::Invalid;
use sake_kernel32_core::codepage::{CodePage, ansi, is_lead, widen};
use sake_kernel32_core::encoding::Encoding;
use sake_winapi::guest::{Guest, Short, Va};
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use super::page::{Page, Stop, Written, padding};
use super::{Kind, NO_PRECISION, Piece, Size, Spec, piece};
use crate::cases::User32Case;
use crate::longs::Halves;

pub(super) const fn broken(text: &'static str) -> Halt {
    Halt::Broken(Broken::State(text))
}

fn unmeasured() -> Halt {
    Halt::Refused(Case::from(User32Case::PrintfUnmeasuredFormat))
}

/// `%p` の、精度が無いときの桁の数 (番地の幅の 16 進の桁)。
const fn pointer_digits(width: Word) -> i32 {
    match width {
        Word::Narrow => 8,
        Word::Wide => 16,
    }
}

/// 文字種 `encoding` の関数の、文字か文字列の引数の文字種。
///
/// # 契約
/// - 後: `h` はバイト、`l`・`w`・`I` は UTF-16、`t` の大文字は UTF-16、大きさの無い大文字は関数と違う方、他は関数と同じ @kani(printf_units) @test(sake::guests printfend::the_default_host_matches_windows)
pub(super) const fn source(encoding: Encoding, size: Size, other: bool) -> Encoding {
    match (size, other, encoding) {
        (Size::Short, _, _) | (Size::Plain | Size::Native, false, Encoding::Ansi) | (Size::Plain, true, Encoding::Wide) => Encoding::Ansi,
        (Size::Long | Size::Pointer | Size::Quad, _, _) | (Size::Plain, true, Encoding::Ansi) | (Size::Native, true, _) | (Size::Plain | Size::Native, false, Encoding::Wide) => Encoding::Wide,
    }
}

/// 文字種 `source` の `%c` の引数 `value` の一単位。
///
/// # 契約
/// - 後: バイトなら下の 8 ビット、UTF-16 なら下の 16 ビット @kani(printf_units) @test(sake::guests printfset::the_default_host_matches_windows)
pub(super) const fn character(source: Encoding, value: u32) -> u16 {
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
pub(super) const fn signed(encoding: Encoding, size: Size, value: u32) -> i32 {
    match (size, encoding) {
        (Size::Short, _) | (Size::Native, Encoding::Ansi) => {
            let [first, second, ..] = value.to_le_bytes();
            // 下の 16 ビットの符号を上へ広げる。
            let high = if second >= 0x80 { 0xFF } else { 0 };
            i32::from_le_bytes([first, second, high, high])
        }
        (Size::Plain | Size::Long | Size::Pointer | Size::Quad, _) | (Size::Native, Encoding::Wide) => value.cast_signed(),
    }
}

/// 精度 `precision` と、`0` の印 `zero`、`%p` かどうか `pointer` の組は測っていないか。
///
/// # 契約
/// - 後: -1 より小さい精度に、`0` の印か `%p` が付く組だけ @kani(printf_fill_and_refusal)
pub(super) const fn refused(precision: i32, zero: bool, pointer: bool) -> bool {
    precision < NO_PRECISION && (zero || pointer)
}

/// 整数の書式を書く。`value` は [`signed`] か零で広げた引数。
///
/// # 契約
/// - 拒む: -1 でない負の精度と、`0` か `%p` の組は `Unsupported`。上限に当たれば `Stop`
/// - 後: 種類の進数の数字を指定で詰めて書く @test(sake::guests printfint::the_default_host_matches_windows) @test(sake::guests printfend::the_default_host_matches_windows)
/// - 失敗: 変えうる page — 上限までを書く
#[flux_rs::sig(fn(Word, &mut Page, Kind, Spec, (bool, u64)) -> Result<Result<(), Stop>, Halt>)]
pub(super) fn integer(width: Word, page: &mut Page, kind: Kind, spec: Spec, (negative, magnitude): (bool, u64)) -> Result<Result<(), Stop>, Halt> {
    let pointer = kind == Kind::Pointer;
    if refused(spec.precision, spec.zero, pointer) {
        return Err(unmeasured());
    }
    let precision = if pointer && spec.precision == NO_PRECISION { pointer_digits(width) } else { spec.precision };
    // 精度があれば `0` の印は効かない。
    let spec = Spec { zero: spec.zero && precision == NO_PRECISION, ..spec };
    let (base, upper, mark): (u64, bool, [Option<u8>; 2]) = match kind {
        Kind::Lower => (16, false, if spec.prefix { [Some(b'x'), Some(b'0')] } else { [None; 2] }),
        Kind::Upper | Kind::Pointer => (16, true, if spec.prefix { [Some(b'X'), Some(b'0')] } else { [None; 2] }),
        Kind::Signed | Kind::Unsigned => (10, false, [negative.then_some(b'-'), None]),
        Kind::Text | Kind::OtherText | Kind::Character | Kind::OtherCharacter => return Err(broken("整数の書式でない種類")),
    };
    let digits = reversed_digits(magnitude, base, upper);
    let mark: Short<u16> = mark.into_iter().flatten().map(u16::from).collect();
    let length = i32::try_from(digits.len()).map_err(|_| broken("整数の桁の数"))?;
    Ok(page.integer(spec, &digits, &mark, padding(spec.width, precision, length, negative)))
}

/// `magnitude` の `base` 進の数字を、下の桁から並べる (0 は一桁の `0`)。`upper` なら 16 進の英字は大文字。
///
/// # 契約
/// - 後: 標準の書式の数字を逆に並べたもの @test(digits_are_the_formatted_ones_reversed)
pub(super) fn reversed_digits(magnitude: u64, base: u64, upper: bool) -> Short<u16> {
    let symbols: &[u8; 16] = if upper { b"0123456789ABCDEF" } else { b"0123456789abcdef" };
    let mut digits = Short::new();
    let mut rest = magnitude;
    loop {
        let digit = rest.checked_rem(base).and_then(|digit| usize::try_from(digit).ok()).and_then(|digit| symbols.get(digit));
        digits.extend(digit.map(|digit| u16::from(*digit)));
        rest = rest.checked_div(base).absent(Absent::PastEnd, 0);
        if rest == 0 {
            return digits;
        }
    }
}

/// `format` を `stack` の引数で書く。
///
/// # 契約
/// - 拒む: [`Stack::convert`] の拒むもの
/// - 後: 書いた出力 (上限に当たればそこまで)。引数か文字列が読めなければ access violation @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests wsprintfw::the_default_host_matches_windows) @test(sake::guests printfend::the_default_host_matches_windows)
#[flux_rs::sig(fn(&[u16], &mut Stack) -> Result<Written, Halt>)]
pub(super) fn render(format: &[u16], stack: &mut Stack<'_>) -> Result<Written, Halt> {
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
            Piece::Convert(kind, spec) => stack.convert(&mut page, kind, spec)?,
        };
        if let Err(stop) = step {
            return Ok(page.finish(Some(stop)));
        }
    }
    Ok(page.finish(None))
}

/// 呼び出し元のスタックに積まれた引数を順に読むもの。
pub(super) struct Stack<'g> {
    /// 書式と出力の文字種。
    pub(super) encoding: Encoding,
    /// 文字種を変えるときの ANSI のコードページ。
    pub(super) code_page: CodePage,
    /// 呼んだプログラムのメモリ。
    pub(super) guest: Guest<'g>,
    /// 次の引数の番地。
    pub(super) slot: Va,
    /// 引数一つの幅 (32 ビットは 4 バイト、x64 は 8 バイト)。
    pub(super) width: Word,
}

impl Stack<'_> {
    /// 次の引数を、引数一つの幅で読む。
    pub(super) fn word(&mut self) -> Result<u64, Halt> {
        let (word, next) = match self.width {
            Word::Narrow => {
                let [word] = self.guest.words::<1>(self.slot)?;
                (u64::from(word), self.slot.wrapping_add(4))
            }
            Word::Wide => (u64::from_le_bytes(self.guest.read(self.slot)?), self.slot.wrapping_add(8)),
        };
        self.slot = next;
        Ok(word)
    }

    /// `%I64d` などの 64 ビットの整数の引数。32 ビットでは二語で、下の語が先。
    pub(super) fn quad(&mut self, first: u64) -> Result<u64, Halt> {
        match self.width {
            Word::Narrow => {
                let high = self.word()?;
                let ([a, b, c, d, ..], [e, f, g, h, ..]) = (first.to_le_bytes(), high.to_le_bytes());
                Ok(Halves { low: u32::from_le_bytes([a, b, c, d]), high: u32::from_le_bytes([e, f, g, h]) }.whole())
            }
            Word::Wide => Ok(first),
        }
    }

    /// `pointer` の 0 で終わる、文字種 `source` の文字列を、文字の単位の並びで読む (精度が短くても終わりの 0 まで読む)。
    ///
    /// # 契約
    /// - 拒む: 読めなければ access violation
    /// - 後: 終わりの 0 までの文字列 @test(a_string_is_written) @test(sake::guests printfset::the_default_host_matches_windows)
    pub(super) fn text(&mut self, source: Encoding, pointer: Va) -> Result<Short<u16>, Halt> {
        let read = match source {
            Encoding::Ansi => self.guest.short_string(pointer)?.map(|bytes| bytes.into_iter().map(u16::from).collect()),
            Encoding::Wide => self.guest.short_wide_string(pointer)?,
        };
        read.ok_or(broken("終わりの無い文字列"))
    }

    /// 文字種 `source` の並び `units` を、出力の文字種の並びにする。`single` は `%c` の一単位。
    ///
    /// # 契約
    /// - 拒む: 1252 の表に無い文字をバイトにするか、932 で変換できない列のある文字列を UTF-16 にするなら `Unsupported`
    /// - 後: 同じ文字種ならそのまま、違えば ANSI のコードページで変えた並び。932 の先行バイト一つだけの `%c` は 0 @test(sake::guests printfset::the_default_host_matches_windows) @test(sake::guests japan::printfset::the_japanese_host_matches_windows)
    pub(super) fn converted(&self, source: Encoding, units: Short<u16>, single: bool) -> Result<Short<u16>, Halt> {
        match (source, self.encoding) {
            (Encoding::Ansi, Encoding::Ansi) | (Encoding::Wide, Encoding::Wide) => Ok(units),
            (Encoding::Wide, Encoding::Ansi) => {
                let bytes = ansi(&units, self.code_page).ok_or(unmeasured())?;
                Ok(bytes.into_iter().map(u16::from).collect())
            }
            (Encoding::Ansi, Encoding::Wide) => {
                let bytes: Short<u8> = units.iter().map(|unit| unit.to_le_bytes()).map(|[low, _]| low).collect();
                if single && self.code_page == CodePage::Japanese && bytes.first().is_some_and(|byte| is_lead(*byte)) {
                    return Ok(Short::from_slice(&[0]));
                }
                let invalid = if single { Invalid::Replace } else { Invalid::Fail };
                widen(&bytes, self.code_page, invalid).map(Short::from_vec).ok_or(unmeasured())
            }
        }
    }

    /// 書式 `kind`・`spec` の引数を読んで、`page` へ書く。
    ///
    /// # 契約
    /// - 拒む: [`integer`] と [`Stack::converted`] の拒むもの、精度が二バイトの `%c` を切る組は `Unsupported`
    /// - 後: 引数を書いたか、上限に当たった `Stop`。引数か文字列が読めなければ access violation @test(sake::guests printfend::the_default_host_matches_windows) @test(sake::guests printfset::the_default_host_matches_windows)
    #[flux_rs::sig(fn(&mut Self, &mut Page, Kind, Spec) -> Result<Result<(), Stop>, Halt>)]
    pub(super) fn convert(&mut self, page: &mut Page, kind: Kind, spec: Spec) -> Result<Result<(), Stop>, Halt> {
        let value = self.word()?;
        let [first, second, third, fourth, ..] = value.to_le_bytes();
        let low = u32::from_le_bytes([first, second, third, fourth]);
        // `I` は番地の幅の整数。
        let size = match (spec.size, self.width) {
            (Size::Pointer, Word::Wide) => Size::Quad,
            (size, Word::Narrow | Word::Wide) => size,
        };
        let spec = Spec { size, ..spec };
        let (other, single) = match kind {
            Kind::Signed | Kind::Unsigned | Kind::Lower | Kind::Upper if spec.size == Size::Quad => {
                let value = self.quad(value)?;
                let long = value.cast_signed();
                let number = if kind == Kind::Signed { (long < 0, long.unsigned_abs()) } else { (false, value) };
                return integer(self.width, page, kind, spec, number);
            }
            Kind::Signed => {
                let value = signed(self.encoding, spec.size, low);
                return integer(self.width, page, kind, spec, (value < 0, u64::from(value.unsigned_abs())));
            }
            Kind::Unsigned | Kind::Lower | Kind::Upper => return integer(self.width, page, kind, spec, (false, u64::from(low))),
            Kind::Pointer => return integer(self.width, page, kind, spec, (false, value)),
            Kind::Text => (false, false),
            Kind::OtherText => (true, false),
            Kind::Character => (false, true),
            Kind::OtherCharacter => (true, true),
        };
        let source = source(self.encoding, spec.size, other);
        let units = if single {
            Short::from_slice(&[character(source, low)])
        } else if value == 0 {
            Short::new()
        } else {
            let pointer = u32::try_from(value).map_err(|_| broken("4 GiB より上の文字列の番地"))?;
            self.text(source, Va::new(pointer))?
        };
        let mut units = self.converted(source, units, single)?;
        // 負の精度は無いのと同じ。
        if let Ok(precision) = usize::try_from(spec.precision) {
            if single && precision != 0 && precision < units.len() {
                return Err(unmeasured());
            }
            units.truncate(precision);
        }
        page.text(spec, &units, source != self.encoding)
    }
}
