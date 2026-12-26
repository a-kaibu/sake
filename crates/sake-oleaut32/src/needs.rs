//! oleaut32 が他の DLL とプロセス全体に頼むこと。oleaut32 の処理の関数が自分の状態 ([`super::Oleaut32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake_gdi32::Gdi;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::Reserved;
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;
use sake_gdi32::surface::Layout;
use sake::win::kernel32::compare;
use sake::win::ole32::{errinfo, flow};

use super::Oleaut32;

/// プロセスで初めて字を比べるなら、最後のエラーを 0 にする (kernel32 の並べ方の準備)。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 並べ方が準備済みになる。準備していなかったなら最後のエラーは 0 @test(sake::guests varcmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 準備済みにした後、最後のエラーを書く途中で止まる
pub(super) fn first_compare(ctx: &mut Ctx<'_, '_, Oleaut32>) -> Result<(), End> {
    compare::first_compare(&mut ctx.base()).map(|_| ())
}

/// ole32 の流れ `stream` の、位置から終わりまでを読む。
///
/// # 契約
/// - 拒む: ole32 の流れの読みが拒むものは `End`
/// - 後: CreateStreamOnHGlobal の流れなら位置から終わりまでのバイトで、位置は終わりへ進む。他は None @test(sake::guests olepicpos::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ole32 の流れの読みに従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<Option<Vec<u8>>, End>)]
pub(super) fn rest_of_stream(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, stream: u32) -> Result<Option<Vec<u8>>, End> {
    flow::rest(&mut ctx.base(), api, stream)
}

/// 並び `layout` の画素 `pixels` から gdi32 の DIB のビットマップを作る。
///
/// # 契約
/// - 前: `pixels` は `layout` の全体のバイト数 @caller
/// - 拒む: gdi32 の `picture_dib` の拒むものは `End`
/// - 後: DIB のビットマップのハンドル @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `picture_dib` に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Layout, &[u8]) -> Result<Hgdi, End>)]
pub(super) fn picture_dib(ctx: &mut Ctx<'_, '_, Oleaut32>, layout: Layout, pixels: &[u8]) -> Result<Hgdi, End> {
    sake_gdi32::api::picture_dib(&mut ctx.on::<Gdi>(), layout, pixels)
}

/// [`picture_dib`] で作ったビットマップを消す。
///
/// # 契約
/// - 拒む: gdi32 の `delete_dib` の拒むものは `End`
/// - 後: ビットマップを消して画素のメモリを解放した @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `delete_dib` に従う
pub(super) fn delete_dib(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, bitmap: Hgdi) -> Result<(), End> {
    sake_gdi32::api::delete_dib(&mut ctx.on::<Gdi>(), api, bitmap)
}

/// 絵のビットマップを DC `dc` の `origin` へそのまま写す。
///
/// # 契約
/// - 拒む: gdi32 の `draw_bitmap` の拒むものは `End`
/// - 後: ビットマップを DC へ写した @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `draw_bitmap` に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32, (i32, i32), Hgdi) -> Result<(), End>)]
pub(super) fn draw_bitmap(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, dc: u32, origin: (i32, i32), bitmap: Hgdi) -> Result<(), End> {
    sake_gdi32::draw_bitmap(&mut ctx.on::<Gdi>(), api, dc, origin, bitmap)
}

/// ole32 の持つスレッドのエラーの情報を入れ替える。
///
/// # 契約
/// - 拒む: ole32 の `set_error_info` の拒むもの
/// - 後: ole32 の答え @test(sake::guests errinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ole32 の `set_error_info` に従う
pub(super) fn set_error_info(ctx: &mut Ctx<'_, '_, Oleaut32>, args: (Reserved, Va)) -> Result<Reply, End> {
    errinfo::set_error_info(&mut ctx.base(), args)
}

/// ole32 の持つスレッドのエラーの情報を渡す。
///
/// # 契約
/// - 拒む: ole32 の `get_error_info` の拒むもの
/// - 後: ole32 の答え @test(sake::guests errinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ole32 の `get_error_info` に従う
pub(super) fn get_error_info(ctx: &mut Ctx<'_, '_, Oleaut32>, args: (Reserved, Va)) -> Result<Reply, End> {
    errinfo::get_error_info(&mut ctx.base(), args)
}
