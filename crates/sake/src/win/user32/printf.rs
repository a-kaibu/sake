//! user32 の wsprintfA (呼び出し元が引数を捨てる cdecl の、数の決まらない引数) と wvsprintfA (引数の列の番地を受け取る)。
//!
//! Windows 実機 (guest/trialmisc.golden の printf.*) で測った書式:
//! - `%d`・`%i` は符号つき、`%u` は符号なしの 10 進、`%x`・`%X` は小文字・大文字の 16 進。`l` と `h` の大きさは 32 ビットの
//!   引数を読む (`%hd` の -3 も `%hu` の 65535 もそのまま)。
//! - 幅は空白で右に寄せ、`-` は左に寄せ、`0` は 0 で埋める。`#` は `0x`・`0X` を前に付ける。
//! - `%s` は 0 で終わる文字列 (NULL は何も書かない)、精度はその文字の数まで。`%c` は一つの文字、`%%` は `%`。
//! - `%` の後の書式でない文字 (`+`・空白・`q`・`]` など) は、幅を捨ててその文字だけを書く。
//! - 返す値は書いた文字の数 (終わりの 0 を含めない)。
//!
//! 測っていない形 (整数の精度、`#` と幅・`0` の組、`0` と `-`・負の数の組、`%ls`・`%hs`・`%S`・`%C`、`%` で終わる書式、
//! 1024 文字を超える出力、16 ビットに収まらない `h` の値、二バイト以上の `%c`) は扱わない使い方として止める。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::{Env, state};
use crate::win::api::At;
use kome::ProcessId;
use sake_cpu::Reg;

/// 書式で文字を書く関数。
pub static APIS: [Api; 2] = [
    api!(User32, "wsprintfA", wsprintf_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "wvsprintfA", wvsprintf_a),
];

/// 書式と文字列を読む長さの上限 (wsprintfA の出力の上限と同じ 1024 文字)。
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
    Literal(u8),
}

/// 書式の `%` の後ろから、一つの書式を読む。
///
/// # 契約
/// - 拒む: `%` で終わる書式は `Unsupported`
/// - 後: 読んだ書式と、その次の位置 @test(sake::guests trialmisc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置は書式の中の位置で、書式の長さまでの値をとる (外は Unsupported)
#[flux_rs::sig(fn(&str, &[u8], usize) -> Result<(Piece, usize), End>)]
fn piece(api: &'static str, format: &[u8], mut at: usize) -> Result<(Piece, usize), End> {
    let mut spec = Spec::default();
    let next = |at: usize| format.get(at).copied().ok_or(unsupported(api, User32Case::PrintfUnmeasuredFormat));
    loop {
        match next(at)? {
            b'-' => spec.left = true,
            b'0' => spec.zero = true,
            b'#' => spec.prefix = true,
            _ => break,
        }
        at = at.saturating_add(1);
    }
    while let Some(digit) = format.get(at).filter(|byte| byte.is_ascii_digit()) {
        spec.width = spec.width.saturating_mul(10).saturating_add(usize::from(digit.wrapping_sub(b'0')));
        at = at.saturating_add(1);
    }
    if next(at)? == b'.' {
        at = at.saturating_add(1);
        let mut precision = 0usize;
        while let Some(digit) = format.get(at).filter(|byte| byte.is_ascii_digit()) {
            precision = precision.saturating_mul(10).saturating_add(usize::from(digit.wrapping_sub(b'0')));
            at = at.saturating_add(1);
        }
        spec.precision = Some(precision);
    }
    match next(at)? {
        b'l' => {
            spec.long = true;
            at = at.saturating_add(1);
        }
        b'h' => {
            spec.short = true;
            at = at.saturating_add(1);
        }
        _ => {}
    }
    let kind = next(at)?;
    let after = at.saturating_add(1);
    match kind {
        b'd' | b'i' | b'u' | b'x' | b'X' | b's' | b'c' => Ok((Piece::Convert(kind, spec), after)),
        b'S' | b'C' => Err(unsupported(api, User32Case::PrintfUnmeasuredFormat)),
        other => Ok((Piece::Literal(other), after)),
    }
}

/// 幅に合わせて詰める。
///
/// # 契約
/// - 後: [`fill_of`] の場所に、その数の空白か 0 を足して `sign` と `body` を並べる
/// - 変える: out
///
/// 篩型で絞らない: バイトは文字の値で、u8 の全ての値をとる
#[flux_rs::sig(fn(&mut Vec<u8>, Spec, &[u8], &[u8]))]
fn pad(out: &mut Vec<u8>, spec: Spec, sign: &[u8], body: &[u8]) {
    let (place, fill) = fill_of(spec, sign.len().saturating_add(body.len()));
    match place {
        Fill::After => {
            out.extend_from_slice(sign);
            out.extend_from_slice(body);
            out.resize(out.len().saturating_add(fill), b' ');
        }
        Fill::Zeros => {
            out.extend_from_slice(sign);
            out.resize(out.len().saturating_add(fill), b'0');
            out.extend_from_slice(body);
        }
        Fill::Before => {
            out.resize(out.len().saturating_add(fill), b' ');
            out.extend_from_slice(sign);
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
#[flux_rs::sig(fn(&str, &mut Vec<u8>, u8, Spec, u32) -> Result<(), End>)]
fn integer(api: &'static str, out: &mut Vec<u8>, kind: u8, spec: Spec, value: u32) -> Result<(), End> {
    if integer_unmeasured(kind, spec, value) {
        return Err(unsupported(api, User32Case::PrintfUnmeasuredFormat));
    }
    let signed = value.cast_signed();
    let (sign, body): (&[u8], String) = match kind {
        b'd' | b'i' if signed < 0 => (b"-", signed.unsigned_abs().to_string()),
        b'd' | b'i' | b'u' => (b"", value.to_string()),
        b'x' => (if spec.prefix { b"0x" } else { b"" }, format!("{value:x}")),
        b'X' => (if spec.prefix { b"0X" } else { b"" }, format!("{value:X}")),
        _ => return Err(state("整数の書式でない種類")),
    };
    pad(out, spec, sign, body.as_bytes());
    Ok(())
}

/// 呼び出し元のスタックに積まれた引数を順に読むもの。
struct Stack<'c, 'e> {
    /// 呼ばれた関数の名前。
    api: &'static str,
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

    /// `pointer` の 0 で終わる文字列を読む。
    ///
    /// # 契約
    /// - 拒む: 1024 文字までに終わらなければ `Unsupported`、止める失敗は `End`
    /// - 後: 読めれば文字列、読めなければアクセス違反の例外の答え
    /// - 変える: self
    /// - 失敗: 変えうる self — 読むときの写しの状態だけ
    ///
    /// 篩型で絞らない: 文字はゲストのメモリの値で、u8 の全ての値をとる
    #[flux_rs::sig(fn(&mut Self, Va) -> Result<Result<Vec<u8>, Reply>, End>)]
    fn text(&mut self, pointer: Va) -> Result<Result<Vec<u8>, Reply>, End> {
        match abi::read_c_string(self.process, self.env, pointer, LIMIT).or_raise(self.at)? {
            Ok(Some(text)) => Ok(Ok(text)),
            Ok(None) => Err(unsupported(self.api, User32Case::PrintfUnmeasuredFormat)),
            Err(reply) => Ok(Err(reply)),
        }
    }
}

/// `format` を `stack` の引数で書く。
///
/// # 契約
/// - 拒む: [`piece`]・[`integer`] の拒む書式、`%ls`・`%hs`・`%lc`・`%hc`、二バイト以上の `%c`、1024 文字を超える出力は `Unsupported`
/// - 後: 書いた文字 (終わりの 0 を含めない)。引数か文字列が読めなければアクセス違反の例外の答え @test(sake::guests trialmisc::the_default_host_matches_windows)
/// - 変える: stack
/// - 失敗: 変えうる stack — 読む途中で止まる
///
/// 篩型で絞らない: 書式と出力はゲストのバイトで、u8 の全ての値をとる
#[flux_rs::sig(fn(&[u8], &mut Stack) -> Result<Result<Vec<u8>, Reply>, End>)]
fn render(format: &[u8], stack: &mut Stack<'_, '_>) -> Result<Result<Vec<u8>, Reply>, End> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while let Some(&byte) = format.get(at) {
        at = at.saturating_add(1);
        if byte != b'%' {
            out.push(byte);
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
                pad(&mut out, spec, b"", &text);
            }
            b'c' => {
                let byte = u8::try_from(value).map_err(|_| unsupported(stack.api, User32Case::PrintfUnmeasuredFormat))?;
                pad(&mut out, spec, b"", &[byte]);
            }
            _ => integer(stack.api, &mut out, kind, spec, value)?,
        }
        if out.len() > LIMIT {
            return Err(unsupported(stack.api, User32Case::PrintfUnmeasuredFormat));
        }
    }
    Ok(Ok(out))
}

/// `wsprintfA(出力, 書式, ...)`。引数はスタックの戻り先の後ろから読む (呼び出し元が捨てる)。
///
/// # 契約
/// - 拒む: [`write`] の拒むもの
/// - 後: [`write`] と同じ @test(sake::guests trialmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn wsprintf_a(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    let at = ctx.at();
    let process = ctx.process();
    let esp = ctx.core().threads.get(&ctx.thread()).ok_or(state("スレッドの状態が無い"))?.cpu.reg(Reg::Esp);
    let [buffer, format] = match abi::read_value::<[u32; 2]>(process, ctx.env(), Va::new(esp).wrapping_add(4)).or_raise(at)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    write(ctx, "wsprintfA", (Va::new(buffer), Va::new(format), Va::new(esp).wrapping_add(12)))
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
    write(ctx, "wvsprintfA", (buffer, format, arguments))
}

/// 関数 `api` の書式の書き出し: `format` を `arguments` から並ぶ引数で `buffer` へ書く。
///
/// # 契約
/// - 拒む: [`render`] の拒む書式。出力・書式・引数・文字列のどれかが読めないか書けなければアクセス違反の例外
/// - 後: 書いた文字と終わりの 0 を出力へ書き、文字の数を返す。最後のエラーは変えない @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests wvsprintf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Va, Va, Va)) -> Result<Reply, End>)]
fn write(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (buffer, format, arguments): (Va, Va, Va)) -> Result<Reply, End> {
    let at = ctx.at();
    let process = ctx.process();
    let format = match abi::read_c_string(process, ctx.env(), format, LIMIT).or_raise(at)? {
        Ok(Some(format)) => format,
        Ok(None) => return Err(unsupported(api, User32Case::PrintfUnmeasuredFormat)),
        Err(reply) => return Ok(reply),
    };
    let mut stack = Stack { api, process, env: ctx.env(), slot: arguments, at };
    let mut bytes = match render(&format, &mut stack)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let count = u32::try_from(bytes.len()).map_err(|_| state("書いた文字の数"))?;
    bytes.push(0);
    match abi::write_bytes(process, ctx.env(), buffer, &bytes).or_raise(at)? {
        Ok(()) => Ok(Reply::Return(count)),
        Err(reply) => Ok(reply),
    }
}

#[cfg(kani)]
mod proofs;
