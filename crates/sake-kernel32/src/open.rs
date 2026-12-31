//! ファイルを開く (kernel32 の `CreateFileA`・`CreateFileW`・`CreateFile2`)。処理は [`sake_winfiles::opening`] にあり、他の
//! 関数はここの口から呼ぶ。

use sake::end::End;
use sake::host::{FileToken, FoldedPath};
use sake::svc::files::{FileKey, Opening};
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::handles::Handle;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::opening::{self, creating};
use sake::win::step;
use sake_winfiles::opening::Entering;
use sake_winfiles::opening::create::{self, CreateArgs};
pub use sake_winfiles::opening::rules::{FILE_SHARE_READ, FILE_SHARE_WRITE};

use sake::win::encoding::Encoding;

/// ファイルを開く関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "CreateFile2", narrow pure(creating) create::create_file_2),
    api!(Kernel32, "CreateFileA", pure(creating) create::create_file_a),
    api!(Kernel32, "CreateFileW", pure(creating) create::create_file_w),
];

/// 記憶域で開いたファイル `file` を表に登録して、指すハンドルを作る ([`opening::register`])。
///
/// # Errors
/// [`opening::register`] の拒むもの。
pub(super) fn register(ctx: &mut Ctx<'_, '_, Kernel32>, file: FileToken, path: FoldedPath, opening: Opening, len: u64) -> Result<(Handle, FileKey), End> {
    opening::register(ctx, Entering { file, len }, path, opening)
}

/// A 版か W 版の CreateFile ([`create::create_file`])。
///
/// # Errors
/// [`create::create_file`] の拒むもの。
pub fn create_file(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Encoding, args: CreateArgs) -> Result<Reply, End> {
    let outcome = create::create_file(creating(ctx), chars, args);
    step::concluded(ctx, api, outcome)
}
