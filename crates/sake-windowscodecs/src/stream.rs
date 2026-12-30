//! IWICStream。
//!
//! 全て Windows 実機 (guest/wicstream.golden) で測った。流れの状態と読み書きの決まりは [`super::flow`]。
//! - 流れの状態だけで答える方法は [`sake_windowscodecs_core::stream`]。Stat は旗を見ず、名前はいつも NULL。
//! - 初期化は一度だけ。断られた初期化は数えない。

use sake_windowscodecs_core::object::releasing;
use super::Windowscodecs;
use super::objects::Object;
use sake_windowscodecs_core::stream::calls;
use sake_windowscodecs_core::stream::io;
use sake_windowscodecs_core::stream::laying as layings;
use super::flow::Flow;
use super::objects::{releasing, counting};
use sake_windowscodecs_core::object::calls as unknown;
use sake::win::api::{Dll, api};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};

mod opening;
mod transfer;

use opening::laying;
use transfer::transferring;

/// IWICStream (IStream の並びの後に、wincodec.h の宣言の順)。
pub static IWICSTREAM: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICStream",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", step(releasing) releasing::Release)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Read", step(transferring) io::Read)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Write", step(transferring) io::Write)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Seek", step(transferring) io::Seek)),
        Slot::Api(api!(Windowscodecs, "IWICStream::SetSize", pure(streams) calls::set_size)),
        Slot::Api(api!(Windowscodecs, "IWICStream::CopyTo", pure(streams) calls::copy_to)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Commit", pure(streams) calls::commit)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Revert", pure(streams) calls::revert)),
        Slot::Api(api!(Windowscodecs, "IWICStream::LockRegion", pure(streams) calls::lock_region)),
        Slot::Api(api!(Windowscodecs, "IWICStream::UnlockRegion", pure(streams) calls::lock_region)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Stat", step(transferring) io::Stat)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Clone", pure(streams) calls::clone_stream)),
        Slot::Api(api!(Windowscodecs, "IWICStream::InitializeFromIStream", step(laying) layings::InitializeFromIStream)),
        Slot::Api(api!(Windowscodecs, "IWICStream::InitializeFromFilename", step(laying) layings::InitializeFromFilename)),
        Slot::Api(api!(Windowscodecs, "IWICStream::InitializeFromMemory", pure(opening) calls::initialize_from_memory)),
        Slot::Api(api!(Windowscodecs, "IWICStream::InitializeFromIStreamRegion", step(laying) layings::InitializeFromIStreamRegion)),
    ],
};

fn opening<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> calls::Opening<'a> {
    let (windowscodecs, ..) = ctx.layers();
    calls::Opening { flows: windowscodecs }
}

impl calls::Flows for Windowscodecs {
    fn flow(&self, at: u32) -> Option<Flow> {
        let Some(Object::Stream(number)) = self.objects.kind_ref(at) else { return None };
        self.flows.counted_value(*number)
    }

    fn set(&mut self, at: u32, flow: Flow) -> bool {
        let Some(&Object::Stream(number)) = self.objects.kind_ref(at) else { return false };
        self.flows.counted_put(number, flow).is_ok()
    }
}

fn streams<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> calls::State<'a> {
    let (windowscodecs, ..) = ctx.layers();
    calls::State { streams: windowscodecs }
}

impl calls::Streams for Windowscodecs {
    fn initialized(&self, at: u32) -> Option<bool> {
        let Some(Object::Stream(number)) = self.objects.kind_ref(at) else { return None };
        self.flows.counted_value(*number).map(|flow: Flow| flow != Flow::New)
    }
}
