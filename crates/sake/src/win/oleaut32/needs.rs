//! oleaut32 が他の DLL とプロセス全体に頼むこと。oleaut32 の処理の関数が自分の状態 ([`super::Oleaut32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Hgdi;
use crate::win::gdi32::surface::Layout;
use crate::win::kernel32::{global, heap};

use super::Oleaut32;

/// ole32 の流れ `stream` の HGLOBAL。
///
/// # 契約
/// - 拒む: なし
/// - 後: CreateStreamOnHGlobal の流れならその HGLOBAL、他は None @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Oleaut32>, u32) -> Option<u32>)]
pub(super) fn hglobal(ctx: &Ctx<'_, '_, Oleaut32>, stream: u32) -> Option<u32> {
    crate::win::ole32::stream::hglobal(&ctx.view().ole32, stream)
}

/// GlobalAlloc のブロック `handle` の中身の場所と頼まれた大きさ (kernel32 のブロックの表)。
///
/// # 契約
/// - 拒む: ブロックでない手、捨てたブロックなら `End`
/// - 後: 中身のヒープのブロックの場所と頼まれた大きさ @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、ブロックの表は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<(u32, u32), End>)]
pub(super) fn picture_contents(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, handle: u32) -> Result<(u32, u32), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    global::block_contents(&Ctx::new(win, env, at), api, handle)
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
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::gdi32::api::picture_dib(&mut Ctx::new(win, env, at), layout, pixels)
}

/// [`picture_dib`] で作ったビットマップを消す。
///
/// # 契約
/// - 拒む: gdi32 の `delete_dib` の拒むものは `End`
/// - 後: ビットマップを消して画素のメモリを解放した @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `delete_dib` に従う
pub(super) fn delete_dib(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, bitmap: Hgdi) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::gdi32::api::delete_dib(&mut Ctx::new(win, env, at), api, bitmap)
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
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::gdi32::draw_bitmap(&mut Ctx::new(win, env, at), api, dc, origin, bitmap)
}

/// プロセスのヒープから `size` バイトのブロックを取る。`zeroed` なら 0 で埋める (SAFEARRAY)。BSTR の置き場所は埋めない。
///
/// # 契約
/// - 拒む: 取れなければ `None` (ヒープは前のまま)
/// - 後: 8 バイトの境の、頼まれた大きさのブロックの先頭 @test(sake::guests samake::the_default_host_matches_windows) @test(sake::guests bstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (ヒープに頼むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32, bool) -> Result<Option<u32>, End>)]
pub(super) fn heap_alloc(ctx: &mut Ctx<'_, '_, Oleaut32>, size: u32, zeroed: bool) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::alloc_bytes(&mut Ctx::new(win, env, at), size, zeroed)
}

/// プロセスのヒープの使っているブロックの先頭か。
///
/// # 契約
/// - 後: 使っているブロックの先頭なら真 @test(sake::guests bstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ヒープの表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> bool)]
pub(super) fn heap_holds(ctx: &mut Ctx<'_, '_, Oleaut32>, start: u32) -> bool {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::size_of(&Ctx::new(win, env, at), start).is_some()
}

/// プロセスのヒープの使っているブロック `start` を、中身を保って `size` バイトへ伸縮する。
///
/// # 契約
/// - 前: `start` はプロセスのヒープの使っているブロックの先頭 @caller
/// - 拒む: 確保できなければ `None` (前のブロックは残る)
/// - 後: 伸縮したブロックの先頭 (動けば前の中身を写す) @test(sake::guests bstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しいブロックを取った後で写す途中で止まる
///
/// 篩型で絞らない: 番地と大きさはどの値でも (ヒープに頼むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32, u32) -> Result<Option<u32>, End>)]
pub(super) fn heap_resize(ctx: &mut Ctx<'_, '_, Oleaut32>, start: u32, size: u32) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::resize_bytes(&mut Ctx::new(win, env, at), start, size, false, true)
}

/// プロセスのヒープの使っているブロック `start` を解放する。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
/// - 後: ブロックを解放して `true` @test(sake::guests sause::the_default_host_matches_windows) @test(sake::guests bstr::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地はどの値でも (ヒープに頼むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> bool)]
pub(super) fn heap_free(ctx: &mut Ctx<'_, '_, Oleaut32>, start: u32) -> bool {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::free_bytes(&mut Ctx::new(win, env, at), start)
}
