//! 画素の形式の変換器 (IWICFormatConverter)。
//!
//! 全て Windows 実機 (guest/wicconvert.golden・guest/wicedge.golden・guest/wicwrap.golden) で測った。
//! - 初期化は一度だけ。引数の形を断ったときだけやり直せて、その後で断ると、源の参照を二つ持ったまま使えない物になる。
//! - 変換の表 (一番近い色) は初期化のときに決まり、源の画素・大きさ・解像度は後から読む。
//! - 源と同じ形式への変換は、ディザもしきい値もパレットも見ずに源をそのまま渡す。

use sake_windowscodecs_core::object::releasing;
use sake_num::{Absent, OrAbsent};
use sake_image::{Converting, Dither, Errors, Format, Order, Palette, Rect, Size};

use std::rc::Rc;

use super::Windowscodecs;
use sake_windowscodecs_core::relay::Relay;
use sake_windowscodecs_core::source::calls as sourcing;
pub(crate) use sake_windowscodecs_core::converting::{Converter, OUTSIDE_HOLDS, Ready, Shown};
use super::factory::format_at;
use super::info::component;
use sake_windowscodecs_core::converting::calls;
use super::loads::{self, inked};
use super::objects::{Halt, Object, object, object_mut, palette_at, releasing, counting};
use sake_windowscodecs_core::object::calls as unknown;
use super::palette::sampled;
use sake_windowscodecs_core::refusal::Refusal;
use sake_windowscodecs_core::grid::lines;
use sake_windowscodecs_core::words::entries;
use super::source::{self, Rows, CopyPalette, CopyPixels, sourced};
use sake::guest::Va;
use sake::win::api::{Dll, api};
use sake::win::ctx::Ctx;
use sake::win::Core;
use sake::win::step::Guest;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::state;

mod choice;
mod copying;
mod supplying;
pub(crate) use sake_windowscodecs_core::converting::initializing::{Asked, ConvertBitmapSource, Initialize};

pub(super) use choice::{chosen_dither, clears, converting, dithered, order_of, refusal, source_palette};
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
        Slot::Api(api!(Windowscodecs, "IWICFormatConverter::Initialize", step(counting) Initialize)),
        Slot::Api(api!(Windowscodecs, "IWICFormatConverter::CanConvert", pure(asking) calls::can_convert::<Inked<'_>>)),
    ],
};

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
