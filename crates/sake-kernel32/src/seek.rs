//! ファイルの位置と長さの関数の表。処理は [`sake_winfiles::seek`] にある。

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::handles::Handle;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::seeking::seeking;
use sake::win::step::ended;
use sake_winfiles::seek::{get_file_size, get_file_size_ex, get_file_type, set_file_pointer, set_file_pointer_ex};

pub(super) use sake_winfiles::seek::Target;

/// ファイルの位置と長さの関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "SetFilePointer", pure(seeking) set_file_pointer),
    api!(Kernel32, "SetFilePointerEx", pure(seeking) set_file_pointer_ex),
    api!(Kernel32, "GetFileSize", pure(seeking) get_file_size),
    api!(Kernel32, "GetFileSizeEx", pure(seeking) get_file_size_ex),
    api!(Kernel32, "GetFileType", pure(seeking) get_file_type),
];

/// ハンドルの指すファイル ([`sake_winfiles::seek::target`])。
///
/// # 契約
/// - 後: [`sake_winfiles::seek::target`] の答え @test(sake::guests seek::the_default_host_matches_windows)
pub(super) fn target(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<Target, End> {
    sake_winfiles::seek::target(seeking(ctx), Handle(handle)).map_err(|halt| ended(api, halt))
}
