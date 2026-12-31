//! 画素の形式の関数の表と、opengl32 の入口の呼び方 ([`sake_gdi32_core::pixelformat`])。文脈は土台の kernel32 のもの。

use std::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, Dll, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::leaf::Requests;
use sake::win::step::{Arrived, Carried, Keep, Port};
use sake::win::{Reply, state};
use sake_gdi32_core::pixelformat::{ChoosePixelFormat, DescribePixelFormat, Forward, GetPixelFormat, SetPixelFormat, SwapBuffers};
use sake_save::Save;

/// 画素の形式の関数。
pub static APIS: [Api; 5] = [
    api!(Gdi32, "ChoosePixelFormat", narrow step(nothing, via Opengl) ChoosePixelFormat),
    api!(Gdi32, "DescribePixelFormat", narrow step(nothing, via Opengl) DescribePixelFormat),
    api!(Gdi32, "GetPixelFormat", narrow step(nothing, via Opengl) GetPixelFormat),
    api!(Gdi32, "SetPixelFormat", narrow step(nothing, via Opengl) SetPixelFormat),
    api!(Gdi32, "SwapBuffers", narrow step(nothing, via Opengl) SwapBuffers),
];

/// 借りる状態は無い。
const fn nothing(_: &mut Ctx<'_, '_, Kernel32>) {}

/// opengl32 の入口。
struct Opengl;

impl Port<Kernel32, Forward> for Opengl {
    fn carry<N: Save + Clone + Debug + 'static>(ask: Forward, ctx: &mut Ctx<'_, '_, Kernel32>, requests: &mut Requests<'_, '_>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let reply = requests.entry(ctx, (Dll::Opengl32, ask.entry), &ask.words)?;
        let Reply::Return(value) = reply else { return Ok(Carried::Later(reply)) };
        Ok(Carried::Now(value, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("opengl32 の入口を待つ続きは積まない"))
    }
}
