//! ビットマップの模様のブラシ (gdi32 の `CreatePatternBrush`・`CreateDIBPatternBrush`・`CreateDIBPatternBrushPt`)。
//!
//! 全て Windows 実機 (guest/bmpmake.golden と guest/gdipat.golden) で測った。
//! - 模様は作ったときのビットマップの写しで、後でビットマップを変えても消しても変わらない。大きさはビットマップの大きさの
//!   まま (8x8 へ切らない) で、ブラシの原点から並べる。
//! - 白黒のビットマップの模様は、描くときの DC の文字の色 (ビット 0) と背景の色 (ビット 1) で塗る。32 ビットの画素は上の
//!   8 ビットまで写す。
//! - `CreateDIBPatternBrush` は GlobalLock して読み、GlobalUnlock する (最後のエラーの変わり方は GlobalUnlock のもの)。

use std::fmt::Debug;

use sake_gdi32_core::brushing::global::{CreateDibPatternBrush, Global};
use sake_gdi32_core::family::Family;
use sake_gdi32_core::brushing::Tile;
use sake_gdi32_core::brushing::calls::{self, Brushes, Brushing};
use super::{Bitmap, Brush, Gdi, Hgdi, Object};
use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;

/// 模様のブラシを作る関数。
pub static APIS: [Api; 3] = [
    api!(Gdi32, "CreatePatternBrush", pure(brushes) calls::create_pattern_brush),
    api!(Gdi32, "CreateDIBPatternBrush", narrow step(brushes) CreateDibPatternBrush),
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

/// 固定と解除は kernel32 の GlobalLock と GlobalUnlock ([`super::needs`])。
impl Carry<Gdi> for Global {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Gdi>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let answered = match self {
            Global::Lock(handle) => super::needs::lock_global(ctx, handle)?,
            Global::Unlock(handle) => {
                super::needs::unlock_global(ctx, handle)?;
                0
            }
        };
        Ok(Carried::Now(answered, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("GlobalLock を待つ続きは積まない"))
    }
}
