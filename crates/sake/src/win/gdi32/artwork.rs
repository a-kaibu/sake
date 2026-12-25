//! Windows の絵 (システムのカーソル) の写しのビットマップ。
//!
//! 絵は Windows のものなので、sake は画素を持たず、大きさと形式だけを答える (Windows 実機 guest/iconinfo.golden の arrow)。
//! 選ぶか画素に触れる関数は [`Bitmap::Artwork`] を見分けて止まる。

use sake_save::Save;
use super::{Bitmap, Gdi, Object};
use crate::end::End;
use crate::win::ctx::Ctx;
use kome::Resource;

/// Windows の絵の写しの、画面と同じ 32 ビットのビットマップの大きさ (画素)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Artwork {
    /// 幅。
    #[save(1)]
    pub width: u32,
    /// 高さ。
    #[save(2)]
    pub height: u32,
}

/// システムのカーソルの色の面の写しのビットマップを作る (GetIconInfo)。絵は Windows のものなので、画素は持たない。
///
/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 画面と同じ 32 ビットのビットマップのハンドル。選ぶか画素に触れる関数は止まる @test(sake::guests iconinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 大きさは呼ぶ側の表の値 (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, u32) -> Result<u32, End>)]
pub(in crate::win) fn insert_artwork(ctx: &mut Ctx<'_, '_, Gdi>, width: u32, height: u32) -> Result<u32, End> {
    let handle = ctx.dll_mut().insert(Object::Bitmap(Bitmap::Artwork(Artwork { width, height }), None)).ok_or(End::Limit(Resource::Objects))?;
    Ok(handle.0)
}
