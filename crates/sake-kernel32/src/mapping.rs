//! 名前の付いた共有メモリの関数の表と、実行の文脈がいる部分。
//!
//! 写像を作る・開く・見え方を置く処理は [`sake_kernel32_core::mapping`] にある。見え方の置き方・外し方・VirtualQuery の見え方は
//! [`sake::win::kernel32::vm`] の見え方の部分。ファイルを裏にする写像の中身の読み込みは [`sake::win::kernel32::mapping::backed`] にある。

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::args::{Ansi, Wide};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::Handle;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::mapping::sections;
use sake::win::step::ended;
use sake_kernel32_core::mapping::calls::{self, flush_view_of_file, map_view_of_file, map_view_of_file_ex, open_file_mapping_a, open_file_mapping_w, unmap_view_of_file};
use sake_kernel32_core::mapping::create::CreateFileMapping;
pub use sake::win::kernel32::mapping::shell::{held, held_below};
pub use sake_winfiles::relocating::rules::USER_MAPPED_FILE;

/// 関数の表。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "CreateFileMappingA", narrow step(sections) CreateFileMapping<Ansi>),
    api!(Kernel32, "CreateFileMappingW", step(sections) CreateFileMapping<Wide>),
    api!(Kernel32, "OpenFileMappingA", narrow pure(sections) open_file_mapping_a),
    api!(Kernel32, "OpenFileMappingW", pure(sections) open_file_mapping_w),
    api!(Kernel32, "MapViewOfFile", pure(sections) map_view_of_file),
    api!(Kernel32, "MapViewOfFileEx", narrow pure(sections) map_view_of_file_ex),
    api!(Kernel32, "UnmapViewOfFile", pure(sections) unmap_view_of_file),
    api!(Kernel32, "FlushViewOfFile", narrow pure(sections) flush_view_of_file),
];

/// ハンドル `mapping` の写像の、64 KiB の倍数の位置 `low` から `size` バイト (0 は終わりまで) を読むだけの見え方。windowscodecs の
/// WICCreateBitmapFromSection が使う。
///
/// # 契約
/// - 前: `low` は 64 KiB の倍数 @caller
/// - 後: [`calls::read_view`] の答え @test(sake::guests wicsection::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, sake_geom::Span<u32>) -> Result<Result<u32, WinError>, End>)]
pub fn read_only(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, mapping: u32, range: sake_geom::Span<u32>) -> Result<Result<u32, WinError>, End> {
    calls::read_view(sections(ctx), Handle(mapping), range).map_err(|halt| ended(api, halt))
}
