//! コマンド行を引数に分ける関数 (shell32 の `CommandLineToArgvW`)。
//!
//! 分け方は `sake-shell32-core` の `argv`。全て Windows 実機 (guest/cmdargv.golden) で測った。
//! - 空の行は実行ファイルのパス一つ。成功は最後のエラーを 0 にする。
//! - 答えは LocalFree で放す一つのブロックで、番地の表 (終わりは NULL) の後に字を並べる。

use sake::win::word::Word;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake_shell32_core::argv;
use crate::shell32::cases::Shell32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_kernel32::codepage::{Length, read_units};
use sake::win::state;

use super::{Shell32, needs};

/// 引数に分ける関数。
pub static APIS: [Api; 1] = [
    api!(Shell32, "CommandLineToArgvW", address_answer command_line_to_argv_w, loads CommandLine),
];

/// # 契約
/// - 拒む: NULL と読めない行、書けない数の出力先、尽きたヒープは `Unsupported`。kome の失敗は `End`
/// - 後: 数の出力先が NULL なら NULL と ERROR_INVALID_PARAMETER。空の行は実行ファイルのパス一つ、他は [`argv::split`] の引数を置いたブロックを返し、数を書いて最後のエラーを 0 にする @test(sake::guests cmdargv::the_default_host_matches_windows)
#[flux_rs::sig(fn(&mut Ctx<Shell32>, (Va, Va)) -> Result<Reply, End>)]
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
    let arguments = if units.is_empty() { vec![needs::exe_path_wide(ctx)] } else { argv::split(&units) };
    let word = if ctx.view().is_wide() { Word::Wide } else { Word::Narrow };
    // 番地の表の大きさは置く所に依らないので、大きさを先に決めてから置く。
    let size = argv::block(0, &arguments, word).map(|bytes| bytes.len()).and_then(|len| u32::try_from(len).ok()).ok_or(state("引数のブロックの大きさ"))?;
    let base = ctx.heap_alloc(size)?.ok_or(unsupported(API, Shell32Case::HeapExhausted))?;
    let bytes = argv::block(base, &arguments, word).ok_or(state("引数のブロックの番地"))?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(base), &bytes).or_unsupported(API, Shell32Case::UnwritableOut)?;
    let number = u32::try_from(arguments.len()).map_err(|_| state("引数の数"))?;
    abi::write_u32(ctx.process(), ctx.env(), count, number).or_unsupported(API, Shell32Case::UnwritableOut)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(base))
}
