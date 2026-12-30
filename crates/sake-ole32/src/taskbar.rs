//! タスクバーの一覧 (CLSID_TaskbarList) の区画を作ることと、方法の表。方法の処理と測った決まりは [`sake_ole32_core::taskbar`]。
//!
//! 他の方法は、呼ばれたら実装していない import として止まる。

use sake::end::End;
use sake::win::api::{api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::ole32::Ole32;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::step::Guest;
use sake_ole32_core::taskbar::{Release, Taskbar, add_ref, init, query_interface, set_progress_state, set_progress_value, wanted};

use crate::porter::Porter;

/// CoCreateInstance の作り手: 新しいタスクバーの一覧の `iid` のポインタ。
///
/// # 契約
/// - 拒む: 答えない IID なら `None` で、何も作らない。測っていない IID と、作れない COM の区画なら `End`
/// - 後: 参照 1 の新しい一覧のポインタ @test(sake::guests taskbar::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, [u8; 16]) -> Result<Option<u32>, End>)]
pub(crate) fn activate(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, iid: [u8; 16]) -> Result<Option<u32>, End> {
    if !wanted(iid).map_err(|case| unsupported(api, case))? {
        return Ok(None);
    }
    let addr = ctx.com_object(&ITASKBARLIST4)?;
    ctx.dll_mut().taskbars.insert(addr);
    Ok(Some(addr))
}

/// 一覧の方法が借りる状態。
fn taskbar<'a>(ctx: &'a mut Ctx<'_, '_, Ole32>) -> Taskbar<'a> {
    let process = ctx.process();
    let (ole32, _, env) = ctx.neighbours();
    Taskbar { guest: Guest::new(env, process), lists: &mut ole32.taskbars }
}

/// ITaskbarList4 (頭は順に IUnknown・ITaskbarList・ITaskbarList2・ITaskbarList3)。並びは shobjidl_core.h の宣言の順。
pub static ITASKBARLIST4: Interface = Interface {
    module: sake::win::api::Dll::Ole32,
    name: "ITaskbarList4",
    slots: &[
        Slot::Api(api!(Ole32, "ITaskbarList::QueryInterface", narrow pure(taskbar) query_interface)),
        Slot::Api(api!(Ole32, "ITaskbarList::AddRef", narrow pure(taskbar) add_ref)),
        Slot::Api(api!(Ole32, "ITaskbarList::Release", narrow step(taskbar, via Porter) Release)),
        Slot::Api(api!(Ole32, "ITaskbarList::HrInit", narrow pure(taskbar) init)),
        Slot::Missing("ITaskbarList::AddTab"),
        Slot::Missing("ITaskbarList::DeleteTab"),
        Slot::Missing("ITaskbarList::ActivateTab"),
        Slot::Missing("ITaskbarList::SetActiveAlt"),
        Slot::Missing("ITaskbarList2::MarkFullscreenWindow"),
        Slot::Api(api!(Ole32, "ITaskbarList3::SetProgressValue", narrow pure(taskbar) set_progress_value)),
        Slot::Api(api!(Ole32, "ITaskbarList3::SetProgressState", narrow pure(taskbar) set_progress_state)),
        Slot::Missing("ITaskbarList3::RegisterTab"),
        Slot::Missing("ITaskbarList3::UnregisterTab"),
        Slot::Missing("ITaskbarList3::SetTabOrder"),
        Slot::Missing("ITaskbarList3::SetTabActive"),
        Slot::Missing("ITaskbarList3::ThumbBarAddButtons"),
        Slot::Missing("ITaskbarList3::ThumbBarUpdateButtons"),
        Slot::Missing("ITaskbarList3::ThumbBarSetImageList"),
        Slot::Missing("ITaskbarList3::SetOverlayIcon"),
        Slot::Missing("ITaskbarList3::SetThumbnailTooltip"),
        Slot::Missing("ITaskbarList3::SetThumbnailClip"),
        Slot::Missing("ITaskbarList4::SetTabProperties"),
    ],
};
