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
use sake::win::args::{ComObject, DataLength, Flags, Offset};
use sake::win::ctx::Ctx;
use sake_save::Save;

use super::{GET_PIXEL_FORMAT, GET_RESOLUTION, GET_SIZE, IID_CONVERTING};
use super::{Call, create, passed, queried};
use crate::Windowscodecs;
use crate::bitmap;
use crate::objects::{Halt, Object, given, object};
use crate::source;

/// 呼んでいる方法の名前。
const API: &str = "IWICBitmapSource";

/// 写していないビットマップ。
#[derive(Clone, Copy, Debug, Save)]
pub struct Lazy {
    /// 源 (参照を一つ持つ)。
    #[save(1)]
    pub(crate) source: u32,
}

/// 写した後に行う方法と、その引数。
#[derive(Clone, Copy, Debug, Save)]
pub enum Use {
    /// CopyPixels。
    #[save(1)]
    Pixels {
        /// 矩形。
        #[save(1)]
        rect: u32,
        /// 行の幅。
        #[save(2)]
        stride: u32,
        /// 置き場のバイト数。
        #[save(3)]
        size: u32,
        /// 置き場。
        #[save(4)]
        out: u32,
    },
    /// Lock。
    #[save(2)]
    Lock {
        /// 矩形。
        #[save(1)]
        rect: u32,
        /// 読み書きの旗。
        #[save(2)]
        flags: u32,
        /// 出力先。
        #[save(3)]
        out: u32,
    },
    /// CopyPalette。
    #[save(3)]
    Palette(#[save(1)] u32),
    /// SetPalette。
    #[save(4)]
    SetPalette(#[save(1)] u32),
    /// SetResolution (四つの語)。
    #[save(5)]
    Resolution(#[save(1)] [u32; 4]),
}

/// 写しを終えた後に行うこと。
#[derive(Clone, Copy, Debug, Save)]
pub struct Fill {
    /// ビットマップ。
    #[save(1)]
    pub(super) this: u32,
    /// 行う方法。
    #[save(2)]
    pub(super) then: Use,
}

/// `this` が写していないビットマップなら、その源。
///
/// # 契約
/// - 後: 他の物なら `None` @test(sake::guests wiclazy::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも
pub(crate) fn source_of(ctx: &Ctx<'_, '_, Windowscodecs>, this: u32) -> Option<u32> {
    match ctx.dll().objects.kind_ref(this) {
        Some(Object::GuestBitmap(lazy)) => Some(lazy.source),
        _ => None,
    }
}

/// 写していないビットマップ `this` の源を写し始め、写し終えたら `then` を行う。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: 源のインターフェイスを尋ねる @test(sake::guests wiclazy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 引数はどの値でも (受け取って処理するだけ)
pub(crate) fn fill(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, this: u32, then: Use) -> Result<Reply, Halt> {
    let start = create::Start::filling(source, Fill { this, then });
    queried(ctx, source, IID_CONVERTING, super::Step::Create(create::Step::Query(start)))
}

/// 写し終えて源を離した後で、方法を行う。
///
/// # 契約
/// - 拒む: 方法の拒むもの
/// - 後: ふつうのビットマップの方法の答え @test(sake::guests wiclazy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 方法の途中で止まる
///
/// 篩型で絞らない: 引数はどの値でも (受け取って処理するだけ)
pub(super) fn used(ctx: &mut Ctx<'_, '_, Windowscodecs>, fill: Fill) -> Result<Reply, Halt> {
    let this = ComObject(fill.this);
    let reply = match fill.then {
        Use::Pixels { rect, stride, size, out } => source::copy_pixels(ctx, (this, Va::new(rect), DataLength(stride), DataLength(size), Va::new(out))),
        Use::Lock { rect, flags, out } => bitmap::lock(ctx, (this, Va::new(rect), Flags(flags), Va::new(out))),
        Use::Palette(out) => source::copy_palette(ctx, (this, Va::new(out))),
        Use::SetPalette(palette) => bitmap::set_palette(ctx, (this, ComObject(palette))),
        Use::Resolution([x0, x1, y0, y1]) => bitmap::set_resolution(ctx, (this, Offset(x0), Offset(x1), Offset(y0), Offset(y1))),
    };
    Ok(reply?)
}

/// 写していないビットマップの、絵の源の方法。
///
/// # 契約
/// - 拒む: CopyPixels の置き場の NULL は E_INVALIDARG
/// - 後: 大きさ・形式・解像度は源の方法そのもの。CopyPalette と CopyPixels は写してから行う @test(sake::guests wiclazy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn answered(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, call: Call) -> Result<Reply, Halt> {
    let Object::GuestBitmap(lazy) = object(ctx, API, this)? else { return Err(sake::win::state("写していないビットマップ").into()) };
    let source = lazy.source;
    match call {
        Call::Size(width, height) => passed(ctx, source, GET_SIZE, vec![sake::win::callback::Arg::Value(width.get()), sake::win::callback::Arg::Value(height.get())]),
        Call::PixelFormat(out) => passed(ctx, source, GET_PIXEL_FORMAT, vec![sake::win::callback::Arg::Value(out.get())]),
        Call::Resolution(across, down) => passed(ctx, source, GET_RESOLUTION, vec![sake::win::callback::Arg::Value(across.get()), sake::win::callback::Arg::Value(down.get())]),
        Call::Palette(out) => fill(ctx, source, this, Use::Palette(out)),
        Call::Pixels(rect, stride, size, out) => {
            given(Va::new(out))?;
            fill(ctx, source, this, Use::Pixels { rect: rect.get(), stride, size, out })
        }
    }
}
