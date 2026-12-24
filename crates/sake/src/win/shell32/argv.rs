//! コマンド行を引数に分ける関数 (shell32 の `CommandLineToArgvW`)。
//!
//! 全て Windows 実機 (guest/cmdargv.golden: 四つの字 `a` `"` `\` 空白 の長さ 5 までの全ての並びと、選んだ行) で測った。
//! - 初めの引数 (プログラムの名前) は、`"` で始まれば次の `"` まで、他は空白か制御の字まで。`\` も `"` もそのまま写す。
//!   空白で始まる行の初めの引数は空。
//! - 残りは空白とタブで分ける (改行は分けない)。`\` は `"` の前だけ二つで一つになり、奇数の後の `"` は字になる。
//!   続いた `"` は三つ目ごとに一つの字になる。
//! - 空の行は実行ファイルのパス一つ。成功は最後のエラーを 0 にする。
//! - 答えは LocalFree で放す一つのブロックで、番地の表 (終わりは NULL) の後に字を並べる。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Shell32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::codepage::{Length, read_units};
use crate::win::state;

use super::{Shell32, needs};

/// 引数に分ける関数。
pub static APIS: [Api; 1] = [
    api!(Shell32, "CommandLineToArgvW", command_line_to_argv_w, loads CommandLine),
];

/// `"` の単位。
const QUOTE: u16 = 0x22;
/// `\` の単位。
const BACKSLASH: u16 = 0x5C;

/// 引数の間の空きの単位か。
///
/// # 契約
/// - 後: 空白かタブなら真 @test(sake::guests cmdargv::the_default_host_matches_windows) @kani(argv_separators)
///
/// 篩型で絞らない: 単位は u16 の全ての値をとる
#[flux_rs::sig(fn(u16) -> bool)]
const fn blank(unit: u16) -> bool {
    matches!(unit, 0x20 | 0x09)
}

/// 引用の無いプログラムの名前を終える単位か (空白・タブ・改行を測った)。
///
/// # 契約
/// - 後: 空白と、それより小さい単位 (制御の字) なら真 @test(sake::guests cmdargv::the_default_host_matches_windows) @kani(argv_separators)
///
/// 篩型で絞らない: 単位は u16 の全ての値をとる
#[flux_rs::sig(fn(u16) -> bool)]
const fn ends_program(unit: u16) -> bool {
    unit <= 0x20
}

/// 空でない行 `line` (終わりの 0 を含めない) の引数。
///
/// # 契約
/// - 後: 上の規則で分けた引数 (一つ以上) @test(sake::guests cmdargv::the_default_host_matches_windows) @kani(argv_split_never_grows)
///
/// 篩型で絞らない: 行はどの長さでも (分けるだけ)
#[flux_rs::sig(fn(&[u16]) -> Vec<Vec<u16>>)]
fn split(line: &[u16]) -> Vec<Vec<u16>> {
    let (program, rest) = match line.strip_prefix(&[QUOTE]) {
        Some(quoted) => cut(quoted, |unit| unit == QUOTE),
        None => cut(line, ends_program),
    };
    let mut out = vec![program.to_vec()];
    let mut rest = after_blanks(rest);
    while !rest.is_empty() {
        let (argument, left) = argument(rest);
        out.push(argument);
        rest = after_blanks(left);
    }
    out
}

/// `ends` が真の初めの単位で分けた前と後 (その単位はどちらにも入れない)。
///
/// # 契約
/// - 後: 無ければ全てと空 @test(sake::guests cmdargv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 行はどの長さでも (分けるだけ)
#[flux_rs::sig(fn(&[u16], fn(u16) -> bool) -> (&[u16], &[u16]))]
fn cut(line: &[u16], ends: fn(u16) -> bool) -> (&[u16], &[u16]) {
    match line.iter().position(|&unit| ends(unit)) {
        Some(at) => (line.get(..at).unwrap_or_default(), line.get(at.saturating_add(1)..).unwrap_or_default()),
        None => (line, &[]),
    }
}

/// 初めの空きを除いた残り。
///
/// # 契約
/// - 後: 空か、空きでない単位で始まる残り @test(sake::guests cmdargv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 行はどの長さでも (除くだけ)
#[flux_rs::sig(fn(&[u16]) -> &[u16])]
fn after_blanks(line: &[u16]) -> &[u16] {
    let start = line.iter().position(|&unit| !blank(unit)).unwrap_or(line.len());
    line.get(start..).unwrap_or_default()
}

/// `line` の初めの引数一つと、その後の残り。
///
/// # 契約
/// - 後: 引用の外の空きか終わりまでの引数。`\` と `"` は上の規則で畳む @test(sake::guests cmdargv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 行はどの長さでも (分けるだけ)
#[flux_rs::sig(fn(&[u16]) -> (Vec<u16>, &[u16]))]
fn argument(line: &[u16]) -> (Vec<u16>, &[u16]) {
    let mut out: Vec<u16> = Vec::new();
    let mut backslashes: usize = 0;
    // 開いた引用の数え: 0 は外、1 は中、2 は `""` の直後。
    let mut quotes: u8 = 0;
    let mut at: usize = 0;
    while let Some(&unit) = line.get(at) {
        if blank(unit) && quotes == 0 {
            break;
        }
        at = at.saturating_add(1);
        if unit != QUOTE {
            backslashes = if unit == BACKSLASH { backslashes.saturating_add(1) } else { 0 };
            out.push(unit);
            continue;
        }
        // `"` の前の `\` は二つで一つ。奇数なら残りの一つが `"` を字にする。
        let literal = backslashes % 2 == 1;
        out.truncate(out.len().saturating_sub(backslashes.div_ceil(2)));
        backslashes = 0;
        if literal {
            out.push(QUOTE);
        } else {
            quotes = quotes.saturating_add(1);
        }
        // 続いた `"` は三つ目ごとに字になる。
        while line.get(at) == Some(&QUOTE) {
            at = at.saturating_add(1);
            quotes = quotes.saturating_add(1);
            if quotes == 3 {
                out.push(QUOTE);
                quotes = 0;
            }
        }
        if quotes == 2 {
            quotes = 0;
        }
    }
    (out, line.get(at..).unwrap_or_default())
}

/// 引数 `arguments` を置くブロックの中身と、ブロックの先頭からの各引数の位置。
///
/// # 契約
/// - 拒む: 大きさが 32 ビットに収まらなければ `None`
/// - 後: `base` に置く、番地の表 (引数ごとの番地と終わりの NULL) と、0 で終わる引数の並び @test(sake::guests cmdargv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (足すだけ)
#[flux_rs::sig(fn(u32, &[Vec<u16>]) -> Option<Vec<u8>>)]
fn block(base: u32, arguments: &[Vec<u16>]) -> Option<Vec<u8>> {
    let table = u32::try_from(arguments.len()).ok()?.checked_add(1)?.checked_mul(4)?;
    let mut bytes = Vec::new();
    let mut next = base.checked_add(table)?;
    for argument in arguments {
        bytes.extend_from_slice(&next.to_le_bytes());
        let units = u32::try_from(argument.len()).ok()?.checked_add(1)?;
        next = next.checked_add(units.checked_mul(2)?)?;
    }
    bytes.extend_from_slice(&0u32.to_le_bytes());
    for argument in arguments {
        for unit in argument.iter().chain(&[0]) {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
    }
    Some(bytes)
}

/// # 契約
/// - 拒む: NULL と読めない行、書けない数の出力先、尽きたヒープは `Unsupported`。kome の失敗は `End`
/// - 後: 数の出力先が NULL なら NULL と ERROR_INVALID_PARAMETER。空の行は実行ファイルのパス一つ、他は [`split`] の引数を置いたブロックを返し、数を書いて最後のエラーを 0 にする @test(sake::guests cmdargv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::sig(fn(&mut Ctx<Shell32>, (u32, u32)) -> Result<Reply, End>)]
fn command_line_to_argv_w(ctx: &mut Ctx<'_, '_, Shell32>, (line, count): (Va, Va)) -> Result<Reply, End> {
    const API: &str = "CommandLineToArgvW";
    if count.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    if line.get() == 0 {
        return Err(unsupported(API, Shell32Case::UnreadableCommandLine));
    }
    let mut units = read_units(ctx.process(), ctx.env(), line.get(), Length::Terminated)?.ok_or(unsupported(API, Shell32Case::UnreadableCommandLine))?;
    units.pop();
    let arguments = if units.is_empty() { vec![needs::exe_path_wide(ctx)] } else { split(&units) };
    // 番地の表の大きさは置く所に依らないので、大きさを先に決めてから置く。
    let size = block(0, &arguments).map(|bytes| bytes.len()).and_then(|len| u32::try_from(len).ok()).ok_or(state("引数のブロックの大きさ"))?;
    let base = needs::heap_block(ctx, size)?.ok_or(unsupported(API, Shell32Case::HeapExhausted))?;
    let bytes = block(base, &arguments).ok_or(state("引数のブロックの番地"))?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(base), &bytes).or_unsupported(API, Shell32Case::UnwritableOut)?;
    let number = u32::try_from(arguments.len()).map_err(|_| state("引数の数"))?;
    abi::write_u32(ctx.process(), ctx.env(), count, number).or_unsupported(API, Shell32Case::UnwritableOut)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(base))
}

#[cfg(kani)]
mod proofs;
