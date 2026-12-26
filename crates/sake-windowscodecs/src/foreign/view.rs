//! ゲストの作った源を毎回読むビットマップ (CreateBitmapFromSource の 0 の作り方) の、画素を読む方法。
//!
//! 全て Windows 実機 (guest/wicview.golden) で測った。
//! - 大きさ・形式・解像度・パレットは作るときの写し。画素は持たない。
//! - CopyPixels は呼んだ側の引数のまま源の方法そのもので、据え付けの間も断らない。
//! - Lock は引数と据え付けを確かめてから、矩形を別のブロックに源から写す。源が断れば据え付けない。書いた画素は捨てる。

use sake::guest::Va;
use sake::win::Reply;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::state;
use sake_image::{Rect, Size};
use sake_save::Save;
use sake_windowscodecs_core::lock::Access;
use sake_windowscodecs_core::rect::inside;

use super::{COPY_PIXELS, asked, failed, passed};
use crate::Windowscodecs;
use crate::bitmap::{self, Held};
use crate::needs;
use crate::objects::{Halt, Object, given, object, write};
use crate::source;

/// 呼んでいる方法の名前。
const API: &str = "IWICBitmap::Lock";

/// 源の写しを待つ間に持つ据え付け。
#[derive(Clone, Copy, Debug, Save)]
pub struct Locking {
    /// ビットマップ。
    #[save(1)]
    this: u32,
    /// 読み書きの旗。
    #[save(2)]
    flags: u32,
    /// 矩形の大きさ。
    #[save(3)]
    size: Size,
    /// 源から写すブロック。
    #[save(4)]
    block: Held,
    /// 出力先。
    #[save(5)]
    out: u32,
}

/// `this` が源を毎回読むビットマップなら、その源。
///
/// # 契約
/// - 後: 他の物なら `None` @test(sake::guests wicview::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 引数はどの値でも (渡すだけ)
pub(super) fn copy(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, [rect, stride, size, out]: [u32; 4]) -> Result<Reply, Halt> {
    passed(ctx, source, COPY_PIXELS, vec![Arg::Value(rect), Arg::Value(stride), Arg::Value(size), Arg::Value(out)])
}

/// Lock。
///
/// # 契約
/// - 拒む: 出力先の NULL と読み書きの旗の無い語は E_INVALIDARG、矩形はビットマップの据え付けと同じ規則、重ねられない据え付けは WINCODEC_ERR_ALREADYLOCKED、ブロックを取れなければ `OutOfMemory`
/// - 後: 矩形をブロックに写す源の呼び出し @test(sake::guests wicview::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(crate) fn lock(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, rect: Va, flags: u32, out: Va) -> Result<Reply, Halt> {
    given(out)?;
    let access = Access::of(flags)?;
    let Object::Bitmap(bitmap) = object(ctx, API, this)? else { return Err(state("源を毎回読むビットマップ").into()) };
    let (source, size, format) = (bitmap.guest().ok_or(state("源を毎回読むビットマップ"))?, bitmap.size, bitmap.format);
    let part: Rect = inside(source::words_at(ctx, rect, size)?, size)?;
    let Object::Bitmap(bitmap) = object(ctx, API, this)? else { return Err(state("源を毎回読むビットマップ").into()) };
    bitmap.locks.locked(access)?;
    let block = bitmap::placed(ctx, format, part.size)?;
    let bytes = block.stride.wrapping_mul(part.size.height);
    let locking = Locking { this, flags, size: part.size, block, out: out.get() };
    let args = vec![Arg::Value(rect.get()), Arg::Value(block.stride), Arg::Value(bytes), Arg::Value(block.at)];
    asked(ctx, source, COPY_PIXELS, args, super::Step::View(locking))
}

/// 源の写しから戻った後で据え付ける。
///
/// # 契約
/// - 拒む: 源の失敗はそのまま返してブロックを返す。出力先に書けなければ access violation
/// - 後: 出力先に据え付けの物 @test(sake::guests wicview::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 据え付けた後で書けずに止まる
///
/// 篩型で絞らない: ゲストの答えはどの値でも
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, locking: Locking, result: u32) -> Result<Reply, Halt> {
    let Locking { this, flags, size, block, out } = locking;
    if failed(result) {
        return if needs::free_block(ctx, block.at) { Ok(Reply::Return(result)) } else { Err(state("据え付けの置き場").into()) };
    }
    // 写しの間に源がこのビットマップを据え付けていれば、据え付けの確かめからやり直す。
    let taken = bitmap::attach(ctx, API, this, Access::of(flags)?, size, block);
    let lock = match taken {
        Ok(lock) => lock,
        Err(halt) => {
            if !needs::free_block(ctx, block.at) {
                return Err(state("据え付けの置き場").into());
            }
            return Err(halt);
        }
    };
    write(ctx, Va::new(out), &lock.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}
