//! アパートメントの終わりと CoCreateInstance の頼み ([`Errand`]) を、サーバの DLL・WMI・葉の DLL の作り手・ゲストの中で動く部品へ運ぶ。

use core::fmt::Debug;

use sake::end::End;
use sake::guest::Va;
use sake::win::args::ComObject;
use sake::win::companions::Deed;
use sake::win::ctx::Ctx;
use sake::win::leaf::Requests;
use sake::win::ole32::Ole32;
use sake::win::step::{Arrived, Carried, Carry, Keep, Port};
use sake::win::state;
use sake_ole32_core::activate::class::QuartzClass;
use sake_ole32_core::activate::{Maker, Part};
use sake_ole32_core::hstream::want::{Got, Held, Want};
use sake_ole32_core::registry::{Done, Errand, StreamAsk, StreamTold};
use sake_ole32_core::request::Request;
use sake_ole32_core::taskbar::Free;
use sake_ole32_core::wmi::Thing;
use sake_ole32_core::wmi::calls::WmiAsk;
use sake_save::Save;

use crate::stream::ISTREAM;
use crate::{flow, needs, taskbar, wmi};

/// 作り手を呼ぶ関数の名前 (作り手の扱わない使い方は、この関数のものになる)。
const CREATE: &str = "CoCreateInstance";

impl Port<Ole32, Free> for Porter {
    fn carry<N: Save + Clone + Debug + 'static>(Free(addr): Free, ctx: &mut Ctx<'_, '_, Ole32>, _: &mut Requests<'_, '_>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        ctx.free_com_object(addr)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("区画を返す頼みは、その場で済む"))
    }
}

/// ole32 の行の運び手。
pub struct Porter;

impl Port<Ole32, Want> for Porter {
    fn carry<N: Save + Clone + Debug + 'static>(ask: Want, ctx: &mut Ctx<'_, '_, Ole32>, _: &mut Requests<'_, '_>, keep: Keep<N>) -> Result<Carried<Got, N>, End> {
        let api = keep.api();
        let got = match ask {
            Want::Contents(memory) => {
                let block = needs::contents(ctx, api, memory)?;
                Got::Held(Held { start: block.at, size: block.size, resets_error: block.resets_error })
            }
            Want::Empty => Got::Handle(needs::empty_block(ctx, api)?),
            Want::Resize { memory, bytes } => Got::Handle(needs::resize_block(ctx, api, memory, bytes)?),
            Want::Free(memory) => {
                needs::free_block(ctx, api, memory)?;
                Got::Done
            }
            Want::Open => Got::Handle(ctx.com_object(&ISTREAM)?),
            Want::Close(addr) => {
                ctx.free_com_object(addr)?;
                Got::Done
            }
        };
        Ok(Carried::Now(got, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Got, End> {
        Err(state("流れの頼みは、その場で済む"))
    }
}

impl Port<Ole32, WmiAsk> for Porter {
    fn carry<N: Save + Clone + Debug + 'static>(ask: WmiAsk, ctx: &mut Ctx<'_, '_, Ole32>, _: &mut Requests<'_, '_>, keep: Keep<N>) -> Result<Carried<Option<u32>, N>, End> {
        let made = match ask {
            WmiAsk::Make(thing) => {
                // 接続をつなぐと読み込まれる DLL。
                if thing == Thing::Services {
                    ctx.parts().1.deeds.mark(Deed::Antimalware);
                }
                Some(ctx.com_object(wmi::interface(thing))?)
            }
            WmiAsk::Block(size) => ctx.heap_alloc(size)?,
        };
        Ok(Carried::Now(made, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<u32>, End> {
        Err(state("区画とブロックを取る頼みは、その場で済む"))
    }
}

impl Port<Ole32, Errand> for Porter {
    fn carry<N: Save + Clone + Debug + 'static>(ask: Errand, ctx: &mut Ctx<'_, '_, Ole32>, requests: &mut Requests<'_, '_>, keep: Keep<N>) -> Result<Carried<Done, N>, End> {
        let done = match ask {
            Errand::Plain(request) => {
                return Ok(match request.carry(ctx, keep)? {
                    Carried::Now(told, keep) => Carried::Now(Done::Plain(told), keep),
                    Carried::Later(reply) => Carried::Later(reply),
                });
            }
            Errand::Unload { last, alone } => {
                ctx.parts().1.deeds.unload_servers(alone);
                if last {
                    requests.apartments_ended(ctx)?;
                }
                Done::Unloaded { automation: needs::automation_present(ctx) }
            }
            Errand::Make { maker, iid } => {
                let (made, deed) = match maker {
                    Maker::Locator => (wmi::activate(ctx, CREATE, iid)?, Deed::WmiLocator),
                    // 載る DLL は測っていない。
                    Maker::Taskbar => (taskbar::activate(ctx, CREATE, iid)?, Deed::Unmeasured),
                    Maker::Leaf(id) => {
                        let class = ctx.core().leaves.class(&id).ok_or(state("作り始めた葉の DLL のクラスが無い"))?;
                        (requests.make(ctx, class, (CREATE, iid))?, class.deed)
                    }
                };
                served(ctx, deed);
                Done::Made(made)
            }
            Errand::Stream(ask) => Done::Stream(streamed(ctx, keep.api(), ask)?),
            Errand::Load(Part::Browser) => {
                // 部品を作ったときに読み込まれる DLL は測っていない。
                ctx.parts().1.deeds.mark(Deed::Unmeasured);
                Done::Loaded(needs::web_browser_maker(ctx)?)
            }
            Errand::Load(Part::Quartz(class)) => {
                let target = needs::quartz_export(ctx, "CreateObject")?;
                served(ctx, match class {
                    QuartzClass::FilterGraph => Deed::GraphClass,
                    // 標本の入れ物だけを作ったときに読み込まれる DLL は測っていない。
                    QuartzClass::MemoryAllocator => Deed::Unmeasured,
                });
                Done::Loaded(target)
            }
        };
        Ok(Carried::Now(done, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Done, End> {
        <Request as Carry<Ole32>>::received(arrived).map(Done::Plain)
    }
}

/// 関数 `api` の、流れへの頼み `ask` を済ませる。
fn streamed(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, ask: StreamAsk) -> Result<StreamTold, End> {
    match ask {
        StreamAsk::Open => {
            let memory = needs::empty_block(ctx, api)?;
            let stream = ctx.com_object(&ISTREAM)?;
            flow::open(ctx, api, stream, memory, true)?;
            return Ok(StreamTold::Opened(Va::new(stream)));
        }
        StreamAsk::Read { stream, count } => return flow::read(ctx, api, ComObject(stream.get()), count).map(StreamTold::Read),
        StreamAsk::Write { stream, bytes } => flow::write(ctx, api, stream.get(), &bytes)?,
        StreamAsk::Rewind(stream) => {
            flow::seek(ctx, api, ComObject(stream.get()), flow::Seek { by: 0, origin: 0 })?;
        }
        StreamAsk::Release(stream) => {
            flow::release(ctx, api, stream.get())?;
        }
    }
    Ok(StreamTold::Finished)
}

/// 動作 `deed` で載るサーバのクラスを使ったことを覚える (一緒に読み込まれた DLL)。
///
/// # 契約
/// - 後: クラスを探したことと、`deed` をしたことになる @test(sake::guests commods::the_default_host_matches_windows) @test(sake::guests wicmods::the_default_host_matches_windows) @test(sake::guests wmimods::the_default_host_matches_windows)
fn served(ctx: &mut Ctx<'_, '_, Ole32>, deed: Deed) {
    let deeds = &mut ctx.parts().1.deeds;
    deeds.mark(Deed::ClassSearch);
    deeds.mark(deed);
}
