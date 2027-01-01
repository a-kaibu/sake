//! ファイルを移す・写す関数 (kernel32 の `MoveFileA`・`MoveFileExA`・`CopyFileA` と W 版)。処理は
//! [`sake_winfiles::relocating`] にあり、他の DLL の関数はここの口から呼ぶ。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::Flags;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::relocating::relocating;
use sake::win::step;
use crate::folders::Chars;
use sake_winfiles::relocating::{self as moves, copy, moving};
pub use sake_winfiles::relocating::Pair;
pub use sake_winfiles::relocating::rules::{copied, copy_error, guarded, move_error};

pub mod ex;

/// 関数の表。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "MoveFileA", narrow pure(relocating) moving::move_file_a),
    api!(Kernel32, "MoveFileW", pure(relocating) moving::move_file_w),
    api!(Kernel32, "MoveFileWithProgressA", narrow pure(relocating) moving::move_file_with_progress_a),
    api!(Kernel32, "MoveFileWithProgressW", pure(relocating) moving::move_file_with_progress_w),
    api!(Kernel32, "CopyFileA", narrow pure(relocating) copy::copy_file_a),
    api!(Kernel32, "CopyFileW", pure(relocating) copy::copy_file_w),
];

/// 文字の形 `chars` のゲストの名前 `from` と `to` を道筋にする ([`moves::read_pair`])。読めないか拒むなら、その答え。
///
/// # Errors
/// [`moves::read_pair`] の拒むもの。
pub(super) fn read_pair(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, from: u32, to: u32) -> Result<Result<Pair, Reply>, End> {
    match moves::read_pair(relocating(ctx), chars, Va::new(from), Va::new(to)) {
        Ok(Ok(pair)) => Ok(Ok(pair)),
        Ok(Err(error)) => ctx.fail(error, sake::win::api::FALSE).map(Err),
        Err(halt) => step::halted(api, ctx.at(), halt).map(Err),
    }
}

/// A 版か W 版の MoveFileEx ([`moving::move_file_ex`])。
///
/// # Errors
/// [`moving::move_file_ex`] の拒むもの。
pub(super) fn move_file_ex(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, args: (Va, Va, Flags)) -> Result<Reply, End> {
    let outcome = moving::move_file_ex(relocating(ctx), chars, args);
    step::concluded(ctx, api, outcome)
}

/// 道筋 `pair.from` を `pair.to` へ移す ([`moving::move_pair`])。
///
/// # Errors
/// [`moving::move_pair`] の拒むもの。
pub fn move_pair(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, pair: &Pair, replace: bool) -> Result<Reply, End> {
    let outcome = moving::move_pair(relocating(ctx), pair, replace);
    step::concluded(ctx, api, outcome)
}

/// 写しが衝突するのは元でなく先か ([`copy::target_held`])。
pub fn target_held(ctx: &mut Ctx<'_, '_, Kernel32>, pair: &Pair) -> bool {
    copy::target_held(relocating(ctx), pair)
}

/// 移す元のディレクトリの中のファイルを開いているか ([`copy::source_held_below`])。
pub fn source_held_below(ctx: &mut Ctx<'_, '_, Kernel32>, pair: &Pair) -> bool {
    copy::source_held_below(relocating(ctx), pair)
}

/// 道筋 `pair.from` のファイルの中身を `pair.to` へ写す ([`copy::copy_pair`])。
///
/// # Errors
/// [`copy::copy_pair`] の拒むもの。
pub fn copy_pair(ctx: &mut Ctx<'_, '_, Kernel32>, pair: &Pair, fail: bool) -> Result<Reply, End> {
    let outcome = copy::copy_pair(relocating(ctx), pair, fail);
    step::concluded(ctx, "CopyFileA", outcome)
}
