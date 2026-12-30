//! アパートメントの終わりと CoCreateInstance の頼み ([`Errand`]) を、サーバの DLL・WMI・葉の DLL の作り手・ゲストの中で動く部品へ運ぶ。

use core::fmt::Debug;

use sake::end::End;
use sake::win::companions::Deed;
use sake::win::ctx::Ctx;
use sake::win::leaf::Requests;
use sake::win::ole32::Ole32;
use sake::win::step::{Arrived, Carried, Carry, Keep, Port};
use sake::win::state;
use sake_ole32_core::activate::class::QuartzClass;
use sake_ole32_core::activate::{Maker, Part};
use sake_ole32_core::registry::{Done, Errand};
use sake_ole32_core::request::Request;
use sake_save::Save;

use crate::{needs, taskbar, wmi};

/// 作り手を呼ぶ関数の名前 (作り手の扱わない使い方は、この関数のものになる)。
const CREATE: &str = "CoCreateInstance";

/// ole32 の行の運び手。
pub struct Porter;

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

/// 動作 `deed` で載るサーバのクラスを使ったことを覚える (一緒に読み込まれた DLL)。
///
/// # 契約
/// - 後: クラスを探したことと、`deed` をしたことになる @test(sake::guests commods::the_default_host_matches_windows) @test(sake::guests wicmods::the_default_host_matches_windows) @test(sake::guests wmimods::the_default_host_matches_windows)
fn served(ctx: &mut Ctx<'_, '_, Ole32>, deed: Deed) {
    let deeds = &mut ctx.parts().1.deeds;
    deeds.mark(Deed::ClassSearch);
    deeds.mark(deed);
}
