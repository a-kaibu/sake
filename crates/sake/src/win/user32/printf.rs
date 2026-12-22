//! user32 の wsprintfA・wsprintfW (呼び出し元が引数を捨てる cdecl の、数の決まらない引数) と wvsprintfA (引数の列の番地を受け取る)。
//!
//! Windows 実機 (A 版は guest/trialmisc.golden の printf.*、W 版は guest/wsprintfw.golden) で測った書式。二つは文字の単位 (バイトと UTF-16) だけが違う:
//! - `%d`・`%i` は符号つき、`%u` は符号なしの 10 進、`%x`・`%X` は小文字・大文字の 16 進。`l` と `h` の大きさは 32 ビットの
//!   引数を読む (`%hd` の -3 も `%hu` の 65535 もそのまま)。
//! - 幅は空白で右に寄せ、`-` は左に寄せ、`0` は 0 で埋める。`#` は `0x`・`0X` を前に付ける。
//! - `%s` は 0 で終わる文字列 (NULL は何も書かない)、精度はその文字の数まで。`%c` は一つの文字、`%%` は `%`。
//! - `%` の後の書式でない文字 (`+`・空白・`q`・`]` など) は、幅を捨ててその文字だけを書く。
//! - 返す値は書いた文字の数 (終わりの 0 を含めない)。
//!
//! 測っていない形 (整数の精度、`#` と幅・`0` の組、`0` と `-`・負の数の組、`%ls`・`%hs`・`%S`・`%C`、`%` で終わる書式、
//! 1024 文字を超える出力、16 ビットに収まらない `h` の値、一単位に収まらない `%c`) は扱わない使い方として止める。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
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

/// 書式と文字列を読む長さの上限 (出力の上限と同じ 1024 文字)。
const LIMIT: usize = 1024;

/// 一つの書式の指定。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Spec {
    /// `-`: 左に寄せる。
    left: bool,
    /// `0`: 0 で埋める。
    zero: bool,
    /// `#`: 16 進に `0x` を付ける。
    prefix: bool,
    /// 幅。
    width: usize,
    /// 精度 (`.` の後の数)。
    precision: Option<usize>,
    /// `h` の大きさ。
    short: bool,
    /// `l` の大きさ。
    long: bool,
}

/// 一つの書式を読んだ結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Piece {
    /// 引数を一つ読む書式 (その種類の文字と指定)。
    Convert(u8, Spec),
    /// 書式でない文字 (`%` の後のそれだけを書く)。
    Literal(u16),
}

/// 書式 `format` (文字の単位の並び) の `at` の数字を読む。
///
/// # 契約
/// - 後: `at` から続く数字の 10 進の値 (数字が無ければ 0) と、その次の位置 @test(sake::guests trialmisc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置は書式の中の位置で、書式の長さまでの値をとる (外は数字なし)
#[flux_rs::spec(fn(&[u16], usize) -> (usize, usize))]
fn number(format: &[u16], mut at: usize) -> (usize, usize) {
    let mut value = 0usize;
    while let Some(digit) = format.get(at).and_then(|&unit| u8::try_from(unit).ok()).filter(u8::is_ascii_digit) {
        value = value.saturating_mul(10).saturating_add(usize::from(digit.wrapping_sub(b'0')));
        at = at.saturating_add(1);
    }
    (value, at)
}

/// 書式の `%` の後ろから、一つの書式を読む。
///
/// # 契約
/// - 拒む: `%` で終わる書式は `Unsupported`
/// - 後: 読んだ書式と、その次の位置 @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests wsprintfw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置は書式の中の位置で、書式の長さまでの値をとる (外は Unsupported)
#[flux_rs::sig(fn(&str, &[u16], usize) -> Result<(Piece, usize), End>)]
fn piece(api: &'static str, format: &[u16], mut at: usize) -> Result<(Piece, usize), End> {
    let mut spec = Spec::default();
    let next = |at: usize| format.get(at).copied().ok_or(unsupported(api, User32Case::PrintfUnmeasuredFormat));
    loop {
        match ascii(next(at)?) {
            Some(b'-') => spec.left = true,
            Some(b'0') => spec.zero = true,
            Some(b'#') => spec.prefix = true,
            _ => break,
        }
        at = at.saturating_add(1);
    }
    (spec.width, at) = number(format, at);
    if ascii(next(at)?) == Some(b'.') {
        let (precision, after) = number(format, at.saturating_add(1));
        spec.precision = Some(precision);
        at = after;
    }
    match ascii(next(at)?) {
        Some(b'l') => {
            spec.long = true;
            at = at.saturating_add(1);
        }
        Some(b'h') => {
            spec.short = true;
            at = at.saturating_add(1);
        }
        _ => {}
    }
    let unit = next(at)?;
    let after = at.saturating_add(1);
    match ascii(unit) {
        Some(kind @ (b'd' | b'i' | b'u' | b'x' | b'X' | b's' | b'c')) => Ok((Piece::Convert(kind, spec), after)),
        Some(b'S' | b'C') => Err(unsupported(api, User32Case::PrintfUnmeasuredFormat)),
        _ => Ok((Piece::Literal(unit), after)),
    }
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

/// `%c` の引数 `value` の、文字種 `encoding` の一単位。
///
/// # 契約
/// - 拒む: 一単位 (A 版は 1 バイト、W 版は UTF-16 の一単位) に収まらなければ `None` (Windows で測っていない)
/// - 後: 引数の値 @kani(printf_units) @test(sake::guests wsprintfw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Encoding, u32) -> Option<u16>)]
fn character(encoding: Encoding, value: u32) -> Option<u16> {
    match encoding {
        Encoding::Ansi => u8::try_from(value).ok().map(u16::from),
        Encoding::Wide => u16::try_from(value).ok(),
    }
}

/// 書式が読む引数の一つ。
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

/// A 版の書式 `format` が読む引数の並び。
///
/// # 契約
/// - 拒む: [`piece`] の拒む書式は `Unsupported`
/// - 後: 引数を読む書式ごとに一つ、書いた順
///
/// 篩型で絞らない: 書式はゲストのバイトで、u8 の全ての値をとる
#[flux_rs::sig(fn(&str, &[u8]) -> Result<Vec<Argument>, End>)]
pub(in crate::win) fn arguments(api: &'static str, format: &[u8]) -> Result<Vec<Argument>, End> {
    let units: Vec<u16> = format.iter().copied().map(u16::from).collect();
    let mut out = Vec::new();
    let mut at = 0usize;
    while let Some(&unit) = units.get(at) {
        at = at.saturating_add(1);
        if ascii(unit) != Some(b'%') {
            continue;
        }
        let (found, after) = piece(api, &units, at)?;
        at = after;
        let Piece::Convert(kind, spec) = found else { continue };
        out.push(match kind {
            b's' => Argument::Text,
            _ if spec.long => Argument::Long,
            b'd' | b'i' => Argument::Signed,
            _ => Argument::Unsigned,
        });
    }
    Ok(out)
}

/// 幅に合わせて詰める。
///
/// # 契約
/// - 後: [`fill_of`] の場所に、その数の空白か 0 を足して `sign` と `body` を並べる
/// - 変える: out
///
/// 篩型で絞らない: 単位は文字の値で、u16 の全ての値をとる
#[flux_rs::sig(fn(&mut Vec<u16>, Spec, &str, &[u16]))]
fn pad(out: &mut Vec<u16>, spec: Spec, sign: &str, body: &[u16]) {
    let (place, fill) = fill_of(spec, sign.len().saturating_add(body.len()));
    match place {
        Fill::After => {
            out.extend(sign.encode_utf16());
            out.extend_from_slice(body);
            out.resize(out.len().saturating_add(fill), u16::from(b' '));
        }
        Fill::Zeros => {
            out.extend(sign.encode_utf16());
            out.resize(out.len().saturating_add(fill), u16::from(b'0'));
            out.extend_from_slice(body);
        }
        Fill::Before => {
            out.resize(out.len().saturating_add(fill), u16::from(b' '));
            out.extend(sign.encode_utf16());
            out.extend_from_slice(body);
        }
    }
}

/// 詰める場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fill {
    /// 後ろに空白 (左寄せ)。
    After,
    /// 符号と数字の間に 0 (0 埋め)。
    Zeros,
    /// 前に空白。
    Before,
}

/// 符号と数字を合わせた長さ `length` を幅に合わせる場所と数。
///
/// # 契約
/// - 後: 左寄せなら後ろ、0 埋めなら間、他は前に、幅から `length` を引いた数 (短くなければ 0) @kani(printf_fill_and_refusal)
///
/// 篩型で絞らない: 長さは書く文字の数で、幅は書式の数
#[flux_rs::sig(fn(Spec, usize) -> (Fill, usize))]
const fn fill_of(spec: Spec, length: usize) -> (Fill, usize) {
    let fill = spec.width.saturating_sub(length);
    let place = if spec.left {
        Fill::After
    } else if spec.zero {
        Fill::Zeros
    } else {
        Fill::Before
    };
    (place, fill)
}

/// 整数の書式で Windows で測っていない組。
///
/// # 契約
/// - 後: 精度、`#` と幅か 0 埋め、0 埋めと左寄せ、`h` で 16 ビットに収まらない値、負の値の 0 埋め、10 進の `#` なら真 @kani(printf_fill_and_refusal)
///
/// 篩型で絞らない: 値はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(u8, Spec, u32) -> bool)]
fn integer_unmeasured(kind: u8, spec: Spec, value: u32) -> bool {
    let decimal_signed = matches!(kind, b'd' | b'i');
    let signed = value.cast_signed();
    spec.precision.is_some()
        || (spec.prefix && (spec.width != 0 || spec.zero))
        || (spec.zero && spec.left)
        || (spec.short && !(u16::try_from(value).is_ok() || (decimal_signed && i16::try_from(signed).is_ok())))
        || (spec.zero && decimal_signed && signed < 0)
        || (spec.prefix && matches!(kind, b'd' | b'i' | b'u'))
}

/// 整数の書式を書く。
///
/// # 契約
/// - 拒む: 精度、`#` と幅か `0` の組、`0` と `-` の組、`0` と負の数の組、`#` の 10 進、16 ビットに収まらない `h` の値は `Unsupported`
/// - 後: 種類の進数の文字を指定で詰めて足す @test(sake::guests trialmisc::the_default_host_matches_windows)
/// - 変える: out
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 値はゲストの引数で、u32 の全ての値をとる
#[flux_rs::sig(fn(&str, &mut Vec<u16>, u8, Spec, u32) -> Result<(), End>)]
fn integer(api: &'static str, out: &mut Vec<u16>, kind: u8, spec: Spec, value: u32) -> Result<(), End> {
    if integer_unmeasured(kind, spec, value) {
        return Err(unsupported(api, User32Case::PrintfUnmeasuredFormat));
    }
    let signed = value.cast_signed();
    let (sign, body): (&str, String) = match kind {
        b'd' | b'i' if signed < 0 => ("-", signed.unsigned_abs().to_string()),
        b'd' | b'i' | b'u' => ("", value.to_string()),
        b'x' => (if spec.prefix { "0x" } else { "" }, format!("{value:x}")),
        b'X' => (if spec.prefix { "0X" } else { "" }, format!("{value:X}")),
        _ => return Err(state("整数の書式でない種類")),
    };
    pad(out, spec, sign, &body.encode_utf16().collect::<Vec<u16>>());
    Ok(())
}

/// 呼び出し元のスタックに積まれた引数を順に読むもの。
struct Stack<'c, 'e> {
    /// 呼んだ関数の名前。
    api: &'static str,
    /// 書式と文字列の文字種。
    encoding: Encoding,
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

    /// `pointer` の 0 で終わる文字列を、文字の単位の並びで読む。
    ///
    /// # 契約
    /// - 拒む: 1024 文字までに終わらなければ `Unsupported`、止める失敗は `End`
    /// - 後: 読めれば文字列、読めなければアクセス違反の例外の答え
    /// - 変える: self
    /// - 失敗: 変えうる self — 読むときの写しの状態だけ
    ///
    /// 篩型で絞らない: 文字はゲストのメモリの値で、u16 の全ての値をとる
    #[flux_rs::sig(fn(&mut Self, Va) -> Result<Result<Vec<u16>, Reply>, End>)]
    fn text(&mut self, pointer: Va) -> Result<Result<Vec<u16>, Reply>, End> {
        let read = match self.encoding {
            Encoding::Ansi => abi::read_c_string(self.process, self.env, pointer, LIMIT)
                .or_raise(self.at)?
                .map(|text| text.map(|bytes| bytes.into_iter().map(u16::from).collect())),
            Encoding::Wide => abi::read_wide(self.process, self.env, pointer, LIMIT).or_raise(self.at)?.map(|text| text.map(|text| text.units().to_vec())),
        };
        match read {
            Ok(Some(text)) => Ok(Ok(text)),
            Ok(None) => Err(unsupported(self.api, User32Case::PrintfUnmeasuredFormat)),
            Err(reply) => Ok(Err(reply)),
        }
    }
}

/// `format` を `stack` の引数で書く。
///
/// # 契約
/// - 拒む: [`piece`]・[`integer`] の拒む書式、`%ls`・`%hs`・`%lc`・`%hc`、一単位に収まらない `%c`、1024 文字を超える出力は `Unsupported`
/// - 後: 書いた文字 (終わりの 0 を含めない)。引数か文字列が読めなければアクセス違反の例外の答え @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests wsprintfw::the_default_host_matches_windows)
/// - 変える: stack
/// - 失敗: 変えうる stack — 読む途中で止まる
///
/// 篩型で絞らない: 書式と出力はゲストの文字の単位で、u16 の全ての値をとる
#[flux_rs::sig(fn(&[u16], &mut Stack) -> Result<Result<Vec<u16>, Reply>, End>)]
fn render(format: &[u16], stack: &mut Stack<'_, '_>) -> Result<Result<Vec<u16>, Reply>, End> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while let Some(&unit) = format.get(at) {
        at = at.saturating_add(1);
        if unit != u16::from(b'%') {
            out.push(unit);
            continue;
        }
        let (found, after) = piece(stack.api, format, at)?;
        at = after;
        if let Piece::Literal(other) = found {
            out.push(other);
            continue;
        }
        let Piece::Convert(kind, spec) = found else { continue };
        if matches!(kind, b's' | b'c') && (spec.long || spec.short) {
            return Err(unsupported(stack.api, User32Case::PrintfUnmeasuredFormat));
        }
        let value = match stack.word()? {
            Ok(value) => value,
            Err(reply) => return Ok(Err(reply)),
        };
        match kind {
            b's' => {
                let mut text = if value == 0 {
                    Vec::new()
                } else {
                    match stack.text(Va::new(value))? {
                        Ok(text) => text,
                        Err(reply) => return Ok(Err(reply)),
                    }
                };
                if let Some(precision) = spec.precision {
                    text.truncate(precision);
                }
                pad(&mut out, spec, "", &text);
            }
            b'c' => {
                let unit = character(stack.encoding, value).ok_or(unsupported(stack.api, User32Case::PrintfUnmeasuredFormat))?;
                pad(&mut out, spec, "", &[unit]);
            }
            _ => integer(stack.api, &mut out, kind, spec, value)?,
        }
        if out.len() > LIMIT {
            return Err(unsupported(stack.api, User32Case::PrintfUnmeasuredFormat));
        }
    }
    Ok(Ok(out))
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
    let mut stack = Stack { api, encoding, process, env: ctx.env(), slot: arguments, at };
    let format = match stack.text(format)? {
        Ok(format) => format,
        Err(reply) => return Ok(reply),
    };
    let units = match render(&format, &mut stack)? {
        Ok(units) => units,
        Err(reply) => return Ok(reply),
    };
    let count = u32::try_from(units.len()).map_err(|_| state("書いた文字の数"))?;
    let mut bytes: Vec<u8> = match encoding {
        // A 版の単位はどれも 1 バイトの値 (書式・文字列・`%c` のバイトと ASCII)。
        Encoding::Ansi => units.iter().map(|unit| unit.to_le_bytes()).map(|[low, _]| low).collect(),
        Encoding::Wide => units.iter().flat_map(|unit| unit.to_le_bytes()).collect(),
    };
    bytes.extend_from_slice(encoding.terminator());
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
