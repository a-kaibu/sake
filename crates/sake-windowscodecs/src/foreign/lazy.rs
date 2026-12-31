//! ゲストの作った源の上の、初めて使うときに全て写すビットマップ (CreateBitmapFromSource の 1 の作り方)。
//!
//! 全て Windows 実機 (guest/wiclazy.golden) で測った。
//! - 作るときは源の GetPixelFormat だけを聞き、源の参照を一つ持つ。
//! - 写すまでの GetSize・GetPixelFormat・GetResolution は、呼んだ側の出力先のまま源に尋ね、源の答えをそのまま返す。
//! - CopyPixels・Lock・CopyPalette・SetPalette・SetResolution が、初めに源を今写す作り方と同じ順で聞いて全て写し、源を離して
//!   から、ふつうのビットマップとして同じ方法を行う。CopyPixels の置き場と Lock の出力先の NULL は、写さずに E_INVALIDARG。
//! - 写しの途中で源が断れば、その HRESULT を返して写していない物のまま残り、次に使うときにもう一度写す。

use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, DataLength, Flags};
use sake::win::step::concluded;
use sake::win::ctx::Ctx;
use sake_windowscodecs_core::making::Fill;
pub use sake_windowscodecs_core::making::Use;

use super::{Call, create};
use crate::Windowscodecs;
use crate::bitmap;
use crate::objects::{Halt, Object, given, object};
use crate::source;

/// 呼んでいる方法の名前。
const API: &str = "IWICBitmapSource";

/// 写していないビットマップ `this` の源を写し始め、写し終えたら `then` を行う。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: 源のインターフェイスを尋ねる @test(sake::guests wiclazy::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(crate) fn fill(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, this: u32, then: Use) -> Result<Reply, Halt> {
    create::filling(ctx, source, Fill { this, then })
}

/// 写し終えて源を離した後で、方法を行う。
///
/// # 契約
/// - 拒む: 方法の拒むもの
/// - 後: ふつうのビットマップの方法の答え @test(sake::guests wiclazy::the_default_host_matches_windows)
pub(super) fn used(ctx: &mut Ctx<'_, '_, Windowscodecs>, fill: Fill) -> Result<Reply, Halt> {
    let this = ComObject(fill.this);
    let reply = match fill.then {
        Use::Pixels { rect, stride, size, out } => return source::copy_pixels_filled(ctx, (this, Va::new(rect), DataLength(stride), DataLength(size), Va::new(out))),
        Use::Lock { rect, flags, out } => return bitmap::lock_filled(ctx, (this, Va::new(rect), Flags(flags), Va::new(out))),
        Use::Palette(out) => return Ok(source::copy_palette_filled(ctx, this, Va::new(out))?),
        Use::Change(change) => {
            let outcome = bitmap::changing(ctx).applied(this, change);
            concluded(ctx, "IWICBitmap", outcome)
        }
    };
    Ok(reply?)
}

/// 写していないビットマップの、絵の源の方法。
///
/// # 契約
/// - 拒む: CopyPixels の置き場の NULL は E_INVALIDARG
/// - 後: 大きさ・形式・解像度は源の方法そのもの。CopyPixels は写してから行う @test(sake::guests wiclazy::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn answered(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, call: Call) -> Result<Reply, Halt> {
    let Object::GuestBitmap(lazy) = object(ctx, API, this)? else { return Err(sake::win::state("写していないビットマップ").into()) };
    let source = lazy.source;
    let Call(rect, stride, size, out) = call;
    given(Va::new(out))?;
    fill(ctx, source, this, Use::Pixels { rect: rect.get(), stride, size, out })
}
