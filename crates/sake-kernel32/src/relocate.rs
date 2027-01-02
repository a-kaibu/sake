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
use sake_winapi::encoding::Encoding;
use sake_winfiles::relocating::{copy, moving};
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

/// A 版か W 版の MoveFileEx ([`moving::move_file_ex`])。
///
/// # Errors
/// [`moving::move_file_ex`] の拒むもの。
pub(super) fn move_file_ex(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Encoding, args: (Va, Va, Flags)) -> Result<Reply, End> {
    let outcome = moving::move_file_ex(relocating(ctx), chars, args);
    step::concluded(ctx, api, outcome)
}
