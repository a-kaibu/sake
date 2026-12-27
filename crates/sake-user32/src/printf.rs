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

use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::word::Word;
use crate::{Encoding, User};
use sake_user32_core::{printf::{Digits, Kind, NO_PRECISION, Piece, Shortfall, Size, Spec, piece, short_of, shortfall}};
use sake::win::state;

mod stack;
mod wide;

use stack::Stack;

/// 書式で文字を書く関数。
pub static APIS: [Api; 3] = [
    wide::variadic_row!("wsprintfA", wide::stacked_a, wide::wsprintf_a, crate::frame::FirstUse::CALLED),
    wide::variadic_row!("wsprintfW", wide::stacked_w, wide::wsprintf_w, crate::frame::FirstUse::BOTH),
    row!(User32, "wvsprintfA", portable wvsprintf_a, crate::frame::FirstUse::UNMEASURED),
];

/// 出力の文字の数の上限 (終わりの 0 を含めない)。
const LIMIT: usize = 1024;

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
const fn source(encoding: Encoding, size: Size, other: bool) -> Encoding {
    match (size, other, encoding) {
        (Size::Short, _, _) | (Size::Plain | Size::Native, false, Encoding::Ansi) | (Size::Plain, true, Encoding::Wide) => Encoding::Ansi,
        (Size::Long | Size::Pointer | Size::Quad, _, _) | (Size::Plain, true, Encoding::Ansi) | (Size::Native, true, _) | (Size::Plain | Size::Native, false, Encoding::Wide) => Encoding::Wide,
    }
}

/// 文字種 `source` の `%c` の引数 `value` の一単位。
///
/// # 契約
/// - 後: バイトなら下の 8 ビット、UTF-16 なら下の 16 ビット @kani(printf_units) @test(sake::guests printfset::the_default_host_matches_windows)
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
const fn signed(encoding: Encoding, size: Size, value: u32) -> i32 {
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

/// `count` が正なら その数、他は 0。
///
/// # 契約
/// - 後: 負なら 0、他は同じ値 @kani(printf_fill_and_refusal)
fn positive(count: i32) -> usize {
    sake::guest::host_len(count.max(0).unsigned_abs())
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
fn padding(width: i32, precision: i32, digits: i32, negative: bool) -> Padding {
    let Shortfall { zeros, fill } = shortfall(Digits { width, precision, digits }, negative);
    Padding { zeros: positive(zeros), fill: positive(fill) }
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
    const fn room(&self) -> usize {
        LIMIT.saturating_sub(self.units.len())
    }

    /// 並び `units` を書く。
    ///
    /// # 契約
    /// - 拒む: 上限に収まらなければ、収まる分を書いて `Stop` (終わりの 0 も返す数も上限)
    /// - 後: 全てを書いた @test(sake::guests printfend::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 収まる分を書く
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
    /// - 失敗: 変えうる self — 収まる分を書く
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
    /// - 失敗: 変えうる self — 上限までの、裏返す前の並び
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
    /// - 失敗: 変えうる self — 収まる分を書く
    #[flux_rs::sig(fn(&mut Self, Spec, &[u16], bool) -> Result<Result<(), Stop>, End>)]
    fn text(&mut self, spec: Spec, text: &[u16], converted: bool) -> Result<Result<(), Stop>, End> {
        let length = i32::try_from(text.len()).map_err(|_| state("文字の並びの長さ"))?;
        let fill = positive(short_of(spec, length));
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
    fn finish(self, stopped: Option<Stop>) -> Written {
        let mut units = self.units;
        let Stop { end, count } = stopped.absent(Absent::Unset, Stop { end: units.len(), count: units.len() });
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
const fn refused(precision: i32, zero: bool, pointer: bool) -> bool {
    precision < NO_PRECISION && (zero || pointer)
}

/// 整数の書式を書く。`value` は [`signed`] か零で広げた引数。
///
/// # 契約
/// - 拒む: -1 でない負の精度と、`0` か `%p` の組は `Unsupported`。上限に当たれば `Stop`
/// - 後: 種類の進数の数字を指定で詰めて書く @test(sake::guests printfint::the_default_host_matches_windows) @test(sake::guests printfend::the_default_host_matches_windows)
/// - 失敗: 変えうる page — 上限までを書く
#[flux_rs::sig(fn(&str, Word, &mut Page, Kind, Spec, (bool, u64)) -> Result<Result<(), Stop>, End>)]
fn integer(api: &'static str, width: Word, page: &mut Page, kind: Kind, spec: Spec, (negative, magnitude): (bool, u64)) -> Result<Result<(), Stop>, End> {
    let pointer = kind == Kind::Pointer;
    if refused(spec.precision, spec.zero, pointer) {
        return Err(unsupported(api, User32Case::PrintfUnmeasuredFormat));
    }
    let precision = if pointer && spec.precision == NO_PRECISION { pointer_digits(width) } else { spec.precision };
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

/// `format` を `stack` の引数で書く。
///
/// # 契約
/// - 拒む: [`Stack::convert`] の拒むもの
/// - 後: 書いた出力 (上限に当たればそこまで)。引数か文字列が読めなければアクセス違反の例外の答え @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests wsprintfw::the_default_host_matches_windows) @test(sake::guests printfend::the_default_host_matches_windows)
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

/// `wvsprintfA(出力, 書式, 引数の列)`。引数は `arguments` から順に並ぶ 32 ビットの語。
///
/// # 契約
/// - 拒む: [`write`] の拒むもの
/// - 後: [`write`] と同じ @test(sake::guests wvsprintf::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Va, Va)) -> Result<Reply, End>)]
fn wvsprintf_a(ctx: &mut Ctx<'_, '_, User>, (buffer, format, arguments): (Va, Va, Va)) -> Result<Reply, End> {
    write(ctx, ("wvsprintfA", Encoding::Ansi), (buffer, format, arguments))
}

/// 文字種 `encoding` の関数 `api` の書式の書き出し: `format` を `arguments` から並ぶ引数で `buffer` へ書く。
///
/// # 契約
/// - 拒む: [`render`] の拒む書式。出力・書式・引数・文字列のどれかが読めないか書けなければアクセス違反の例外
/// - 後: 書いた文字と終わりの 0 を出力へ書き、文字の数を返す。最後のエラーは変えない @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests wsprintfw::the_default_host_matches_windows) @test(sake::guests wvsprintf::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (&str, Encoding), (Va, Va, Va)) -> Result<Reply, End>)]
fn write(ctx: &mut Ctx<'_, '_, User>, (api, encoding): (&'static str, Encoding), (buffer, format, arguments): (Va, Va, Va)) -> Result<Reply, End> {
    let at = ctx.at();
    let process = ctx.process();
    let code_page = ctx.core().code_page;
    let width = if ctx.view().is_wide() { Word::Wide } else { Word::Narrow };
    let mut stack = Stack { api, encoding, code_page, process, env: ctx.env(), slot: arguments, width, at };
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

#[cfg(kani)]
mod proofs;
