//! 名前の付いた共有メモリの関数の表と、実行の文脈がいる部分。
//!
//! 写像を作る・開く・見え方を置く処理は [`sake_kernel32_core::mapping`] にある。見え方の置き方・外し方・VirtualQuery の見え方は
//! [`crate::win::kernel32::vm`] の見え方の部分。ファイルを裏にする写像の中身の読み込みは [`backed`] にある。

pub mod backed;
mod image;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::Handle;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::mapping::{SectionKey, sections};
use sake::win::step::{concluded, ended};
use sake_kernel32_core::mapping::calls::{self, flush_view_of_file, map_view_of_file, map_view_of_file_ex, open_file_mapping_a, open_file_mapping_w, unmap_view_of_file};
use sake_kernel32_core::mapping::create::{Args, Asked, Made, create_mapping};
use sake_kernel32_core::sync::named::NameAt;
use crate::mapping::backed::load_backed;

/// 関数の表。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "CreateFileMappingA", create_file_mapping_a),
    api!(Kernel32, "CreateFileMappingW", portable create_file_mapping_w),
    api!(Kernel32, "OpenFileMappingA", narrow pure(sections) open_file_mapping_a),
    api!(Kernel32, "OpenFileMappingW", pure(sections) open_file_mapping_w),
    api!(Kernel32, "MapViewOfFile", pure(sections) map_view_of_file),
    api!(Kernel32, "MapViewOfFileEx", narrow pure(sections) map_view_of_file_ex),
    api!(Kernel32, "UnmapViewOfFile", pure(sections) unmap_view_of_file),
    api!(Kernel32, "FlushViewOfFile", narrow pure(sections) flush_view_of_file),
];

/// `CreateFileMappingA`。
///
/// # 契約
/// - 後: 既定の ANSI コードページの名前の [`create`] の答え @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemapro::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Args) -> Result<Reply, End>)]
fn create_file_mapping_a(ctx: &mut Ctx<'_, '_, Kernel32>, (file, security, protect, high, low, name): Args) -> Result<Reply, End> {
    let asked = Asked { file, security: security.at().get(), protect: protect.0, high: high.0, low: low.0 };
    create(ctx, "CreateFileMappingA", asked, NameAt::Ansi(name))
}

/// `CreateFileMappingW`。
///
/// # 契約
/// - 後: UTF-16 の名前の [`create`] の答え (A 版の同じ名前と同じ写像) @test(sake::guests filemapro::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Args) -> Result<Reply, End>)]
fn create_file_mapping_w(ctx: &mut Ctx<'_, '_, Kernel32>, (file, security, protect, high, low, name): Args) -> Result<Reply, End> {
    let asked = Asked { file, security: security.at().get(), protect: protect.0, high: high.0, low: low.0 };
    create(ctx, "CreateFileMappingW", asked, NameAt::Wide(name))
}

/// 名前を読んで写像を作り、ファイルを裏にする写像なら中身の読み込みを出して待つ。
///
/// # 契約
/// - 後: [`create_mapping`] の答え。中身を読む写像は [`load_backed`] の答え @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemapro::the_default_host_matches_windows)
fn create(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, asked: Asked, name: NameAt) -> Result<Reply, End> {
    let name = sake::win::kernel32::namespace::read(ctx, api, name)?;
    match create_mapping(sections(ctx), asked, name) {
        Ok(Made::Done(answer)) => concluded(ctx, api, Ok(answer)),
        Ok(Made::Load(load)) => load_backed(ctx, api, asked.file, load),
        Err(halt) => concluded(ctx, api, Err(halt)),
    }
}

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

/// 写像のハンドルを閉じた (CloseHandle) ことを数える ([`calls::close`])。
///
/// # 契約
/// - 後: [`calls::close`] の結果 @test(sake::guests filemap2::the_default_host_matches_windows)
pub(crate) fn close(ctx: &mut Ctx<'_, '_, Kernel32>, key: SectionKey) -> Result<(), End> {
    calls::close(sections(ctx), key).map_err(|halt| ended("CloseHandle", halt))
}
