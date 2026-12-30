//! AddRef と Release — 参照の数とオブジェクトの終わり。
//!
//! 通知のオブジェクトが生きているバッファは、見せる参照が 0 でも通知のために残る。通知のオブジェクトを手放すと、参照の無いバッファも外す。

use kome::ObjectId;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Lifecycle, kind_of, refused, retain};
use crate::buffer::Buffers;
use crate::cases::DsoundCase;
use crate::object::{Kind, Object};

/// `AddRef`。
///
/// # Errors
///
/// DirectSound のオブジェクトでないか、数があふれれば止める。
///
/// # 契約
/// - 後: 参照を一つ増やして増やした後の数を返す @test(prop_references_count_up_and_down) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub fn add_ref(view: Buffers<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(retain(view.objects, this.0)?))
}

/// 外すオブジェクトの残りの仕事。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Phase {
    /// 出力を進めた。
    Advanced,
    /// 出力を閉じた。
    Closed,
    /// 通知のスレッドを起こした。`base` は返すデータの領域。
    Signalled {
        /// 返すデータの領域。
        base: Option<u32>,
    },
    /// データの領域を返した。
    Freed,
    /// COM の区画を返した。
    Gone,
}

/// 頼みの後の一手。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Releasing {
    /// Release の戻り値。
    pub answer: u32,
    /// 今外しているオブジェクトの番地。
    pub target: u32,
    /// その仕事の進み。
    pub phase: Phase,
    /// 続けて外すオブジェクトの番地 (前から)。
    pub queue: Vec<u32>,
    /// 最後に参照を一つ手放す装置 (CoCreateInstance で作った facade が持つもの)。
    pub device: Option<u32>,
}

/// `Release`。
///
/// # 契約
/// - 拒む: DirectSound のオブジェクトでなければ `Halt` @test(prop_references_count_up_and_down)
/// - 後: 参照を一つ減らして残りの数を返す。0 ならオブジェクトと区画を外す @test(sake::dsound dsound::the_dsound_scenario_matches_windows) @test(sake::guests comdsound::the_default_host_matches_windows) @test(prop_the_last_reference_removes_the_object)
pub struct Release;

/// `this` の参照を一つ手放し、外すなら続きの一手。
fn drop_reference(view: &mut Buffers<'_>, this: u32) -> Result<(u32, Option<Releasing>), Halt> {
    let object = view.objects.get_mut(&this).ok_or(refused(DsoundCase::NotDirectSoundObject))?;
    object.refs = object.refs.saturating_sub(1);
    let answer = object.refs;
    if answer != 0 || matches!(&object.kind, Kind::Buffer(buffer) if buffer.notify_hold) {
        return Ok((answer, None));
    }
    let mut queue = Vec::new();
    if let Kind::Notify { buffer } = &object.kind {
        let owner = *buffer;
        if let Some(owner_object) = view.objects.get_mut(&owner)
            && let Kind::Buffer(owner_buffer) = &mut owner_object.kind
        {
            if owner_buffer.notify_object == Some(this) {
                owner_buffer.notify_object = None;
            }
            owner_buffer.notify_hold = false;
            if owner_object.refs == 0 {
                queue.push(owner);
            }
        }
    }
    let device = match kind_of(view.objects, this)? {
        Kind::DeviceUnknown { device, holds: true } => Some(*device),
        Kind::DeviceUnknown { .. } | Kind::Device(_) | Kind::Buffer(_) | Kind::BufferUnknown { .. } | Kind::Notify { .. } | Kind::NotifyUnknown { .. } => None,
    };
    queue.insert(0, this);
    let releasing = Releasing { answer, target: this, phase: Phase::Gone, queue, device };
    Ok((answer, Some(releasing)))
}

/// 次に外すオブジェクトへ進む。無ければ答える。
fn next_object(view: &mut Buffers<'_>, mut releasing: Releasing) -> Result<Step<Lifecycle, Releasing>, Halt> {
    loop {
        if releasing.queue.is_empty() {
            let Some(device) = releasing.device.take() else { return Ok(Step::Done(Answer::new(releasing.answer))) };
            let object = view.objects.get_mut(&device).ok_or(refused(DsoundCase::NotDirectSoundObject))?;
            object.refs = object.refs.saturating_sub(1);
            if object.refs == 0 {
                releasing.queue.push(device);
            }
            continue;
        }
        releasing.target = releasing.queue.remove(0);
        if matches!(view.objects.get(&releasing.target).map(|object| &object.kind), Some(Kind::Buffer(_))) {
            releasing.phase = Phase::Advanced;
            return Ok(Step::Ask(Lifecycle::Advance(releasing.target), releasing));
        }
        return remove(view, releasing);
    }
}

/// オブジェクトを表から外し、バッファなら通知のスレッドとデータの領域を手放す。
fn remove(view: &mut Buffers<'_>, mut releasing: Releasing) -> Result<Step<Lifecycle, Releasing>, Halt> {
    let target = releasing.target;
    let object = view.objects.remove(&target).ok_or(Halt::Broken(sake_core::end::Broken::State("外す DirectSound のオブジェクトが無い")))?;
    let Kind::Buffer(buffer) = object.kind else {
        releasing.phase = Phase::Gone;
        return Ok(Step::Ask(Lifecycle::FreeObject(target), releasing));
    };
    let wake: Option<ObjectId> = buffer.notify_service.map(|(_, wake)| wake);
    // DuplicateSoundBuffer が共有する PCM は最後のバッファで返す。
    let shared = view.objects.values().any(|other| matches!(&other.kind, Kind::Buffer(b) if b.memory == buffer.memory));
    let base = buffer.memory.filter(|_| !shared).map(|(base, _)| base);
    if let Some(device) = buffer.primary
        && let Some(Object { kind: Kind::Device(device), .. }) = view.objects.get_mut(&device)
    {
        device.primary_kept = Some(buffer);
    }
    match wake {
        Some(wake) => {
            releasing.phase = Phase::Signalled { base };
            Ok(Step::Ask(Lifecycle::Signal(wake), releasing))
        }
        None => Ok(free_data(releasing, base)),
    }
}

/// データの領域を返す。無ければ区画を返す。
const fn free_data(mut releasing: Releasing, base: Option<u32>) -> Step<Lifecycle, Releasing> {
    if let Some(base) = base {
        releasing.phase = Phase::Freed;
        return Step::Ask(Lifecycle::FreePages(base), releasing);
    }
    releasing.phase = Phase::Gone;
    Step::Ask(Lifecycle::FreeObject(releasing.target), releasing)
}

impl Operation for Release {
    type Args = (ComObject,);
    type State<'a> = Buffers<'a>;
    type Ask = Lifecycle;
    type Next = Releasing;

    fn start(mut view: Buffers<'_>, (this,): Self::Args) -> Result<Step<Lifecycle, Releasing>, Halt> {
        let (answer, releasing) = drop_reference(&mut view, this.0)?;
        match releasing {
            Some(releasing) => next_object(&mut view, releasing),
            None => Ok(Step::Done(Answer::new(answer))),
        }
    }

    fn resume(mut view: Buffers<'_>, mut releasing: Releasing, _: u32) -> Result<Step<Lifecycle, Releasing>, Halt> {
        match releasing.phase {
            Phase::Advanced => {
                releasing.phase = Phase::Closed;
                Ok(Step::Ask(Lifecycle::Close(releasing.target), releasing))
            }
            Phase::Closed => remove(&mut view, releasing),
            Phase::Signalled { base } => Ok(free_data(releasing, base)),
            Phase::Freed => Ok(free_data(releasing, None)),
            Phase::Gone => next_object(&mut view, releasing),
        }
    }
}
