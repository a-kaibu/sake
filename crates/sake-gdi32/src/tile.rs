//! ビットマップの模様のブラシ (gdi32 の `CreatePatternBrush`・`CreateDIBPatternBrush`・`CreateDIBPatternBrushPt`)。
//!
//! 全て Windows 実機 (guest/bmpmake.golden と guest/gdipat.golden) で測った。
//! - 模様は作ったときのビットマップの写しで、後でビットマップを変えても消しても変わらない。大きさはビットマップの大きさの
//!   まま (8x8 へ切らない) で、ブラシの原点から並べる。
//! - 白黒のビットマップの模様は、描くときの DC の文字の色 (ビット 0) と背景の色 (ビット 1) で塗る。32 ビットの画素は上の
//!   8 ビットまで写す。
//! - `CreateDIBPatternBrush` は GlobalLock して読み、GlobalUnlock する (最後のエラーの変わり方は GlobalUnlock のもの)。

use sake::win::args::{Hglobal, Number};

use sake_gdi32_core::family::Family;
use sake_gdi32_core::brushing::Tile;
use sake_gdi32_core::brushing::calls::{self, Brushes, Brushing};
use sake_gdi32_core::tile::table_len;
use super::surface::Quad;
use super::{Bitmap, Brush, Gdi, Hgdi, Object};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api};
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use sake::win::Reply;
use sake::win::step::concluded;

/// 模様のブラシを作る関数。
pub static APIS: [Api; 3] = [
    api!(Gdi32, "CreatePatternBrush", pure(brushes) calls::create_pattern_brush),
    api!(Gdi32, "CreateDIBPatternBrush", create_dib_pattern_brush),
    api!(Gdi32, "CreateDIBPatternBrushPt", narrow pure(brushes) calls::packed_brush),
];

/// 模様のブラシを作る関数の借りるもの。
fn brushes<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Brushing<'a> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    Brushing { table: gdi, guest: sake::win::step::Guest::new(env, process) }
}

impl Brushes for Gdi {
    fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap> {
        self.bitmap(handle)
    }

    fn add_tile(&mut self, tile: Tile) -> Option<Hgdi> {
        self.insert_tile(tile)
    }
}

impl Gdi {
    /// 模様のブラシを登録してハンドルを返す。
    ///
    /// # 契約
    /// - 拒む: オブジェクトが尽きれば `None` で何も変えない
    /// - 後: 模様をハンドルで引けるブラシ @test(sake::guests bmpmake::the_default_host_matches_windows)
    fn insert_tile(&mut self, tile: Tile) -> Option<Hgdi> {
        let coming = self.handles.coming(Family::Brush)?;
        let handle = self.insert(Object::Brush(Brush::Tile(coming)))?;
        self.tiles.insert(handle, tile);
        Some(handle)
    }

    /// ブラシ `handle` の模様。
    ///
    /// # 契約
    /// - 拒む: 模様のブラシでなければ `None`
    /// - 後: 作ったときの模様 @test(sake::guests bmpmake::the_default_host_matches_windows)
    pub(super) fn tile(&self, handle: Hgdi) -> Option<&Tile> {
        self.tiles.get(&handle)
    }
}

/// # 契約
/// - 拒む: kernel32 の GlobalLock と GlobalUnlock の拒む手、[`calls::packed_brush`] の拒むもの
/// - 後: NULL なら NULL。他は GlobalLock した詰めた DIB の模様のブラシ ([`calls::packed_brush`]) で、GlobalUnlock してから返す (鍵が残らなければ最後のエラーは 0、残れば変わらない) @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 鍵を足した後で止まる
/// - 順序: 鍵を足し、読んで作り、鍵を外す
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hglobal, Number)) -> Result<Reply, End>)]
fn create_dib_pattern_brush(ctx: &mut Ctx<'_, '_, Gdi>, (packed, usage): (Hglobal, Number)) -> Result<Reply, End> {
    const API: &str = "CreateDIBPatternBrush";
    if packed.0 == 0 {
        return Ok(Reply::Return(0));
    }
    let at = super::needs::lock_global(ctx, packed.0)?;
    let answer = calls::packed_brush(brushes(ctx), (Va::new(at), usage));
    let made = concluded(ctx, API, answer)?;
    super::needs::unlock_global(ctx, packed.0)?;
    Ok(made)
}

/// 見出しの後ろの番地 `table` に続く `count` 個の RGBQUAD の色表を読む。
///
/// # 契約
/// - 拒む: 色表を読めなければ `End`
/// - 後: 並びの順の色 @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32) -> Result<Vec<Quad>, End>)]
pub(super) fn color_table(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, table: u32, count: u32) -> Result<Vec<Quad>, End> {
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(table), host_len(table_len(count))).or_unsupported(api, Gdi32Case::UnreadableBitmapInfo)?;
    Ok(calls::quads(&bytes))
}
