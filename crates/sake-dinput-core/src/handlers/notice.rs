//! 状態が変わったときと取得を失ったときに立てるイベント。

use kome::ObjectId;
use sake_save::Save;
use sake_winapi::args::{ComObject, Handle};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::holding::acquired;
use super::{Desk, Desks, View, device, front};
use crate::device::{DI_OK, DIERR_ACQUIRED, E_HANDLE};

/// ホストに頼むこと: イベントの参照の数を増減する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refs {
    /// 参照を持つ。
    Retain(ObjectId),
    /// 参照を放す。
    Release(ObjectId),
}

impl Ask for Refs {
    type Reply = ();
}

/// 頼みの後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Swap {
    /// 放す前のイベント。
    pub old: Option<ObjectId>,
    /// 戻り値。
    pub result: u32,
}

/// IDirectInputDevice8::SetEventNotification。
///
/// # 契約
/// - 拒む: 装置でないポインタは `Halt` @test(an_event_is_held_while_it_is_set)
/// - 後: 取得していれば DIERR_ACQUIRED、NULL は外して DI_OK、イベントでないハンドルは E_HANDLE、他は [`Device::set_event`](crate::device::Device::set_event) の答え。据えている間はイベントの参照を持つ @test(an_event_is_held_while_it_is_set) @test(sake::guests dinputnotify::the_default_host_matches_windows)
pub struct SetEventNotification<F>(core::marker::PhantomData<F>);

impl<F: Desks> Operation for SetEventNotification<F> {
    type Args = (ComObject, Handle);
    type State<'a> = View<'a, F::Desk<'a>>;
    type Ask = Refs;
    type Next = Swap;

    fn start(mut view: Self::State<'_>, (this, handle): (ComObject, Handle)) -> Result<Step<Refs, Swap>, Halt> {
        if acquired(&mut view, this.0)? {
            return Ok(Step::Done(Answer::new(DIERR_ACQUIRED)));
        }
        let event = if handle.0 == 0 {
            None
        } else {
            let Some(event) = view.desk.event(handle) else { return Ok(Step::Done(Answer::new(E_HANDLE))) };
            Some(event)
        };
        let front = front(&mut view, this.0)?;
        let device = device(view.objects, this.0)?;
        let old = device.event();
        let result = device.set_event(front, event);
        // ハンドルが閉じられてもイベントに触れるように、据えている間は参照を持つ。
        match (result, event, old) {
            (DI_OK, Some(event), _) => Ok(Step::Ask(Refs::Retain(event), Swap { old, result })),
            (DI_OK, None, Some(old)) => Ok(Step::Ask(Refs::Release(old), Swap { old: None, result })),
            _ => Ok(Step::Done(Answer::new(result))),
        }
    }

    fn resume(_: Self::State<'_>, Swap { old, result }: Swap, (): ()) -> Result<Step<Refs, Swap>, Halt> {
        Ok(match old {
            Some(old) => Step::Ask(Refs::Release(old), Swap { old: None, result }),
            None => Step::Done(Answer::new(result)),
        })
    }
}
