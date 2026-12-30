//! 画素の形式の変換器 (IWICFormatConverter)。
//!
//! 全て Windows 実機 (guest/wicconvert.golden・guest/wicedge.golden・guest/wicwrap.golden) で測った。
//! - 初期化は一度だけ。引数の形を断ったときだけやり直せて、その後で断ると、源の参照を二つ持ったまま使えない物になる。
//! - 変換の表 (一番近い色) は初期化のときに決まり、源の画素・大きさ・解像度は後から読む。
//! - 源と同じ形式への変換は、ディザもしきい値もパレットも見ずに源をそのまま渡す。

use sake_windowscodecs_core::object::releasing;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_image::{Converting, Dither, Errors, Format, Order, Palette, Rect, Size, clear_below};

use std::rc::Rc;

use super::Windowscodecs;
use sake_windowscodecs_core::relay::Relay;
use sake_windowscodecs_core::source::calls as sourcing;
pub(crate) use sake_windowscodecs_core::converting::{Converter, OUTSIDE_HOLDS, Ready, Shown};
use super::cases::WindowscodecsCase;
use super::factory::format_at;
use super::info::component;
use sake_windowscodecs_core::converting::calls;
use super::foreign;
use super::loads::{self, inked};
use super::objects::{Halt, Object, given, object, object_mut, palette_at, releasing, retain, settled, counting};
use sake_windowscodecs_core::object::calls as unknown;
use super::palette::sampled;
use sake_windowscodecs_core::refusal::Refusal;
use sake_windowscodecs_core::grid::lines;
use sake_windowscodecs_core::words::{Halves, entries};
use super::source::{self, Rows, CopyPalette, CopyPixels, sourced};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Dll, api, unsupported};
use sake::win::args::{ComObject, EnumNumber, Offset, ValueType};
use sake::win::ctx::Ctx;
use sake::win::Core;
use sake::win::step::Guest;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::state;

mod choice;
mod copying;

pub(super) use choice::{chosen_dither, clears, converting, dithered, order_of, refusal, source_palette};
use choice::prepared;
pub(super) use copying::{converted};

/// IWICFormatConverter。並びは wincodec.h の宣言の順。
pub static IWICFORMATCONVERTER: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICFormatConverter",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", step(releasing) releasing::Release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetSize", step(sourced) Relay<sourcing::GetSize>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetPixelFormat", step(sourced) Relay<sourcing::GetPixelFormat>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetResolution", step(sourced) Relay<sourcing::GetResolution>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPalette", step(counting) CopyPalette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPixels", step(counting) CopyPixels)),
        Slot::Api(api!(Windowscodecs, "IWICFormatConverter::Initialize", initialize)),
        Slot::Api(api!(Windowscodecs, "IWICFormatConverter::CanConvert", pure(asking) calls::can_convert::<Inked<'_>>)),
    ],
};

/// Initialize の、形式の他の引数。
#[derive(Clone, Copy, Debug, Save)]
pub struct Asked {
    /// WICBitmapDitherType。
    pub(super) dither: u32,
    /// パレットの物 (NULL なら 0)。
    pub(super) palette: u32,
    /// 透明度のしきい値。
    pub(super) threshold: f64,
    /// WICBitmapPaletteType。
    pub(super) kind: u32,
}

/// WICConvertBitmapSource の引数: ディザもしきい値も無く、索引の形式へは絵の色から選んだパレットを使う。
pub(super) const CHOSEN: Asked = Asked { dither: 0, palette: 0, threshold: 0.0, kind: 1 };

/// IWICFormatConverter::Initialize。
///
/// # 契約
/// - 拒む: 変換器でない物、WIC の物でない源とパレットなら `End`
/// - 後: 初期化した後は WINCODEC_ERR_WRONGSTATE、源の NULL と 0〜100 でないしきい値は E_INVALIDARG で、変換器は前のまま。初期化していない源はその源の答えで、その源の参照を一つ持つが、もう一度初期化できる (前に断った源の参照は減らさない)。その後の拒み (知らない形式・範囲の外のディザかパレットの種類・要るパレットが無い) は変換器を使えなくする。他は源の参照を持って S_OK @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicscaler::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 源の参照を増やした後で止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject, Va, EnumNumber, EnumNumber, Offset, Offset, ValueType)) -> Result<Reply, End>)]
fn initialize(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, under, format, dither, palette, low, high, kind): (ComObject, ComObject, Va, EnumNumber, EnumNumber, Offset, Offset, ValueType)) -> Result<Reply, End> {
    let threshold = Halves { low: low.0, high: high.0 }.double();
    let asked = Asked { dither: dither.0, palette: palette.0, threshold, kind: kind.0 };
    if super::transform::guest_source(ctx, under.0) {
        return match foreign::convert::start(ctx, this.0, under.0, format, asked) {
            Ok(reply) => Ok(reply),
            Err(halt) => settled(Err(halt)),
        };
    }
    settled(initialized(ctx, "IWICFormatConverter::Initialize", this.0, under.0, format, asked))
}

/// [`initialize`] の中身。
///
/// # 契約
/// - 拒む: [`initialize`] の拒むもの
/// - 後: 変換器は初期化した @test(sake::guests wicconvert::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 源の参照を増やした後で止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, u32, Va, Asked) -> Result<(), Halt>)]
pub(super) fn initialized(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, under: u32, format: Va, asked: Asked) -> Result<(), Halt> {
    let Object::Converter(state) = object(ctx, api, this)? else { return Err(unsupported(api, WindowscodecsCase::NotWicObject).into()) };
    state.open()?;
    given(Va::new(under))?;
    let clear = clear_below(asked.threshold).ok_or(Refusal::InvalidArgument)?;
    if let Err(refused) = source::outside(ctx, api, under) {
        if matches!(refused, Halt::Answer(_)) {
            retain(ctx, api, under)?;
            *object_mut(ctx, api, this)? = Object::Converter(Converter::Refused(under));
        }
        return Err(refused);
    }
    let next = match prepared(ctx, api, under, format, (asked, clear)) {
        Ok(ready) => Converter::Ready(ready),
        Err(Halt::End(end)) => return Err(end.into()),
        Err(refused @ Halt::Answer(_)) => {
            let broken = Converter::Broken(under);
            for held in broken.holds() {
                retain(ctx, api, held)?;
            }
            *object_mut(ctx, api, this)? = Object::Converter(broken);
            return Err(refused);
        }
    };
    for held in next.holds() {
        retain(ctx, api, held)?;
    }
    *object_mut(ctx, api, this)? = Object::Converter(next);
    Ok(())
}

/// CMYK の変換器を作ることを覚える所。
struct Inked<'a> {
    /// 一度だけすること。
    once: &'a mut loads::Once,
    /// プロセスの核。
    core: &'a mut Core,
}

impl calls::Inking for Inked<'_> {
    fn ink_asked(&mut self) -> bool {
        loads::ink_asked(self.once, self.core)
    }
}

/// CanConvert の行が借りる状態。
fn asking<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> calls::State<'a, Inked<'a>> {
    let process = ctx.process();
    let (windowscodecs, _, core, env) = ctx.layers();
    let Windowscodecs { objects, listed, once, .. } = windowscodecs;
    calls::State { objects, listed, inking: Inked { once, core }, component, guest: Guest::new(env, process) }
}
