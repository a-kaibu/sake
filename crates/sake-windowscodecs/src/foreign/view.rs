//! ゲストの作った源を毎回読むビットマップ (CreateBitmapFromSource の 0 の作り方) の、画素を読む方法。
//!
//! 全て Windows 実機 (guest/wicview.golden) で測った。
//! - 大きさ・形式・解像度・パレットは作るときの写し。画素は持たない。
//! - CopyPixels は呼んだ側の引数のまま源の方法そのもので、据え付けの間も断らない。
//! - Lock は引数と据え付けを確かめてから、矩形を別のブロックに源から写す (core の `bitmap::calls::locking`)。

use sake::win::Reply;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;

use super::{COPY_PIXELS, passed};
use crate::Windowscodecs;
use crate::objects::{Halt, Object};

/// `this` がゲストの作った源を毎回読むビットマップなら、その源。
///
/// # 契約
/// - 後: 他の物なら `None` @test(sake::guests wicview::the_default_host_matches_windows)
pub(crate) fn source_of(ctx: &Ctx<'_, '_, Windowscodecs>, this: u32) -> Option<u32> {
    match ctx.dll().objects.kind_ref(this) {
        Some(Object::Bitmap(bitmap)) => bitmap.guest(),
        _ => None,
    }
}

/// CopyPixels。呼んだ側の引数のまま源を呼び、その答えをそのまま返す。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: 源の CopyPixels の呼び出し @test(sake::guests wicview::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn copy(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, [rect, stride, size, out]: [u32; 4]) -> Result<Reply, Halt> {
    passed(ctx, source, COPY_PIXELS, vec![Arg::Value(rect), Arg::Value(stride), Arg::Value(size), Arg::Value(out)])
}
