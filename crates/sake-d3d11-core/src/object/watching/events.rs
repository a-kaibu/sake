//! IDXGIDevice2::EnqueueSetEvent。

use sake_save::Save;
use sake_winapi::args::{ComObject, Handle};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{EVENT, NOTHING, Notice, Watching};
use crate::cases::D3d11CoreCase;
use crate::object::lookup::device;

/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// 仕事の終わりの知らせの途中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Setting {
    /// ハンドルが何かを待つ。
    Named(u32),
    /// イベントが立つのを待つ。
    Raised,
}

/// IDXGIDevice2::EnqueueSetEvent。
///
/// sake の描画は呼んだ時に終わるので、イベントはすぐに立つ。
///
/// # 契約
/// - 拒む: 装置でない、イベントでない物のハンドル
/// - 後: ハンドルが NULL か開いていなければ E_INVALIDARG。他はイベントを立てて S_OK @test(sake_d3d11_core::object::watching::tests::only_an_event_is_set) @test(sake::guests dxgiwork::the_default_host_matches_windows)
pub struct EnqueueSetEvent;

impl Operation for EnqueueSetEvent {
    type Args = (ComObject, Handle);
    type State<'a> = Watching<'a>;
    type Ask = Notice;
    type Next = Setting;

    fn start(state: Watching<'_>, (this, event): Self::Args) -> Result<Step<Notice, Setting>, Halt> {
        device(state.objects, this.0)?;
        Ok(Step::Ask(Notice::Named(event.0), Setting::Named(event.0)))
    }

    fn resume(_: Watching<'_>, next: Setting, found: u32) -> Result<Step<Notice, Setting>, Halt> {
        match next {
            Setting::Named(handle) => match found {
                NOTHING => Ok(Step::Done(Answer::new(E_INVALIDARG))),
                EVENT => Ok(Step::Ask(Notice::Raise(handle), Setting::Raised)),
                _ => Err(Halt::Refused(D3d11CoreCase::EventHandle.into())),
            },
            Setting::Raised => Ok(Step::Done(Answer::new(0))),
        }
    }
}
