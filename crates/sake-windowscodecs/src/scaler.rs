//! 大きさの変換 (IWICBitmapScaler)。
//!
//! 全て Windows 実機 (guest/wicscaler.golden) で測った。
//! - 一度だけ初期化でき、断った初期化は何も残さない。知らない補間を断ったときだけは、答えるはずだった形式を GetPixelFormat が答える。
//! - 索引の源のパレットは初期化のときに写し、源の画素と解像度は後から読む。パレットは答えない。
//! - 源を一行ずつ読み、前の CopyPixels で読んだ行を使い回す ([`Held`]、guest/wicorder.golden)。
//! - JPEG の絵は、答えの大きさに足りる一番小さい 1/8・1/4・1/2 に縮めて読んでから計算する (guest/wicshrink.golden)。
//! - CopyPixels の拒み方は切り抜きと同じ。

pub(crate) use sake_windowscodecs_core::scaling::State;

use sake_windowscodecs_core::object::releasing;
use sake_windowscodecs_core::object::calls as unknown;
use sake_windowscodecs_core::relay::Relay;
use sake_windowscodecs_core::scaling::calls::{self, Supplied, Wanted};
use sake_windowscodecs_core::source::calls as sourcing;
use super::loads::inked;
use super::objects::{Halt, Object, made, releasing, counting};
use super::source::{self, CopyPalette, CopyPixels, sourced};
use super::Windowscodecs;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Dll, api};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_save::Save;
use sake_winapi::invoke::Invoke;

/// IWICBitmapScaler。並びは wincodec.h の宣言の順。
pub static IWICBITMAPSCALER: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmapScaler",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", step(releasing) releasing::Release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetSize", step(sourced) Relay<sourcing::GetSize>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetPixelFormat", step(sourced) Relay<sourcing::GetPixelFormat>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetResolution", step(sourced) Relay<sourcing::GetResolution>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPalette", step(counting) CopyPalette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPixels", step(counting) CopyPixels)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapScaler::Initialize", step(initializing) calls::InitializeScaler)),
    ],
};

/// 初期化の行が借りる状態。
fn initializing<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> calls::State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    let Windowscodecs { objects, listed, .. } = windowscodecs;
    calls::State { objects, listed, guest: Guest::new(env, process) }
}

impl Carry<Windowscodecs> for Wanted {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<Supplied, N>, End> {
        let supplied = match self {
            Self::Call(invoke) => {
                return Ok(match Carry::<Windowscodecs>::carry(invoke, ctx, keep)? {
                    Carried::Now(returned, keep) => Carried::Now(Supplied::Returned(returned), keep),
                    Carried::Later(reply) => Carried::Later(reply),
                });
            }
            Self::SourcePalette(under) => match source::palette(ctx, "IWICBitmapScaler::Initialize", under) {
                Ok(palette) => Supplied::Palette(Ok(palette)),
                Err(Halt::Answer(Reply::Return(code))) => Supplied::Palette(Err(code)),
                Err(Halt::Answer(_)) => return Err(state("源のパレットの失敗が HRESULT でない")),
                Err(Halt::End(end)) => return Err(end),
            },
            Self::NewPalette => Supplied::Made(made(ctx, Object::Palette(sake_image::Palette::default()))?),
            Self::DropPalette(palette) => match super::foreign::create::dropped(ctx, palette) {
                Ok(()) => Supplied::Done,
                Err(Halt::End(end)) => return Err(end),
                Err(Halt::Answer(_)) => return Err(state("パレットの物を消せない")),
            },
            Self::Inked => {
                inked(ctx)?;
                Supplied::Done
            }
        };
        Ok(Carried::Now(supplied, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Supplied, End> {
        <Invoke as Carry<Windowscodecs>>::received(arrived).map(Supplied::Returned)
    }
}
