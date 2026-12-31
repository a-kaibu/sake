//! QueryInterface — 実機の行列 (dsound.golden の qi-*・buf-qi-*、dsound8.golden の second-qi-dsb8-same)。
//!
//! 自身の IID は同じポインタ、IUnknown は別の facade、他は NULL と E_NOINTERFACE。

use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::{
    E_NOINTERFACE, Face, IID_IDIRECTSOUND, IID_IDIRECTSOUND8, IID_IDIRECTSOUNDBUFFER, IID_IDIRECTSOUNDBUFFER8, IID_IDIRECTSOUNDNOTIFY, IID_IUNKNOWN, Lifecycle,
    device_answers, kind_of, refused, retain,
};
use crate::buffer::Buffers;
use crate::cases::DsoundCase;
use crate::object::{Kind, Object, Version};
use crate::result::DS_OK;

/// DSBCAPS_CTRLPOSITIONNOTIFY。
const POSITION_NOTIFY: u32 = 0x100;

/// 照会への答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    /// このオブジェクトの参照を増やして返す。
    Existing(u32),
    /// 新しい facade を作って返す。
    Made(Made),
    /// 持たない。
    None,
}

/// 作る facade。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Made {
    /// 装置の IUnknown。
    Device(u32),
    /// バッファの IUnknown。
    Buffer(u32),
    /// バッファの IDirectSoundNotify。
    Notify(u32),
    /// 通知の IUnknown。
    NotifyUnknown(u32),
}

impl Made {
    /// 仮想関数の表。
    const fn face(self) -> Face {
        match self {
            Self::Device(_) => Face::DeviceUnknown,
            Self::Buffer(_) => Face::BufferUnknown,
            Self::Notify(_) => Face::Notify,
            Self::NotifyUnknown(_) => Face::NotifyUnknown,
        }
    }

    /// facade の種類。
    const fn kind(self) -> Kind {
        match self {
            Self::Device(device) => Kind::DeviceUnknown { device, holds: false },
            Self::Buffer(buffer) => Kind::BufferUnknown { buffer },
            Self::Notify(buffer) => Kind::Notify { buffer },
            Self::NotifyUnknown(notify) => Kind::NotifyUnknown { notify },
        }
    }
}

/// オブジェクト `this` への `wanted` の照会の答え。
///
/// # Errors
///
/// DirectSound のオブジェクトでないか、測っていない照会なら拒む。
///
/// # 契約
/// - 後: 実機の行列通り @test(prop_every_object_answers_its_own_interface) @test(sake::guests dsound8::the_default_host_matches_windows)
pub fn answer(objects: &BTreeMap<u32, Object>, this: u32, wanted: [u8; 16]) -> Result<Reply, Halt> {
    let unknown = wanted == IID_IUNKNOWN;
    Ok(match kind_of(objects, this)? {
        Kind::Device(device) => {
            if device_answers(device.version, wanted) {
                Reply::Existing(this)
            } else if unknown {
                Reply::Made(Made::Device(this))
            } else {
                Reply::None
            }
        }
        Kind::DeviceUnknown { device, .. } => {
            if wanted == IID_IDIRECTSOUND8 {
                return Err(refused(DsoundCase::UnmeasuredFacadeQuery));
            }
            if unknown {
                Reply::Existing(this)
            } else if wanted == IID_IDIRECTSOUND {
                Reply::Existing(*device)
            } else {
                Reply::None
            }
        }
        Kind::Buffer(buffer) => {
            let eight = buffer.version == Version::Eight;
            if wanted == IID_IDIRECTSOUNDBUFFER8 && eight && buffer.primary.is_some() {
                return Err(refused(DsoundCase::PrimaryBuffer8Query));
            }
            if wanted == IID_IDIRECTSOUNDBUFFER || (wanted == IID_IDIRECTSOUNDBUFFER8 && eight) {
                Reply::Existing(this)
            } else if unknown {
                Reply::Made(Made::Buffer(this))
            } else if wanted == IID_IDIRECTSOUNDNOTIFY && buffer.flags & POSITION_NOTIFY != 0 {
                match buffer.notify_object {
                    Some(made) => Reply::Existing(made),
                    None => Reply::Made(Made::Notify(this)),
                }
            } else {
                Reply::None
            }
        }
        Kind::BufferUnknown { buffer } => {
            if wanted == IID_IDIRECTSOUNDBUFFER8 {
                return Err(refused(DsoundCase::UnmeasuredFacadeQuery));
            }
            if unknown {
                Reply::Existing(this)
            } else if wanted == IID_IDIRECTSOUNDBUFFER {
                Reply::Existing(*buffer)
            } else {
                Reply::None
            }
        }
        Kind::Notify { .. } => {
            if wanted == IID_IDIRECTSOUNDNOTIFY {
                Reply::Existing(this)
            } else if unknown {
                Reply::Made(Made::NotifyUnknown(this))
            } else {
                Reply::None
            }
        }
        Kind::NotifyUnknown { notify } => {
            if unknown {
                Reply::Existing(this)
            } else if wanted == IID_IDIRECTSOUNDNOTIFY {
                Reply::Existing(*notify)
            } else {
                Reply::None
            }
        }
    })
}

/// facade を作った後の一手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Making {
    /// 作るもの。
    pub made: Made,
    /// 番地を書く先。
    pub out: WordOut,
}

/// ポインタ `pointer` を `out` に書く。
///
/// # Errors
///
/// 書けなければ拒む。
fn give(view: &mut Buffers<'_>, out: WordOut, pointer: u32) -> Result<(), Halt> {
    refuse_fault(view.guest.write(out.at(), &out.encoded(pointer)), DsoundCase::UnwritableOut)
}

/// `QueryInterface`。
///
/// # 契約
/// - 拒む: DirectSound のオブジェクトでない、読めない IID、書けない出力先なら `Halt` @test(prop_every_object_answers_its_own_interface)
/// - 後: 実機の行列通り出力先を埋める @test(sake::dsound dsound::the_dsound_scenario_matches_windows) @test(sake::guests dsound8::the_default_host_matches_windows)
pub struct QueryInterface;

impl Operation for QueryInterface {
    type Args = (ComObject, Va, WordOut);
    type State<'a> = Buffers<'a>;
    type Ask = Lifecycle;
    type Next = Making;

    fn start(mut view: Buffers<'_>, (this, iid, out): Self::Args) -> Result<Step<Lifecycle, Making>, Halt> {
        let wanted: [u8; 16] = refuse_fault(view.guest.read::<16>(iid), DsoundCase::UnreadableArgs)?;
        match answer(view.objects, this.0, wanted)? {
            Reply::Existing(pointer) => {
                retain(view.objects, pointer)?;
                give(&mut view, out, pointer)?;
                Ok(Step::Done(Answer::new(DS_OK)))
            }
            Reply::Made(made) => Ok(Step::Ask(Lifecycle::New(made.face()), Making { made, out })),
            Reply::None => {
                give(&mut view, out, 0)?;
                Ok(Step::Done(Answer::new(E_NOINTERFACE)))
            }
        }
    }

    fn resume(mut view: Buffers<'_>, Making { made, out }: Making, address: u32) -> Result<Step<Lifecycle, Making>, Halt> {
        view.objects.insert(address, Object { refs: 1, kind: made.kind() });
        if let Made::Notify(buffer) = made {
            let Some(Kind::Buffer(owner)) = view.objects.get_mut(&buffer).map(|object| &mut object.kind) else { return Err(refused(DsoundCase::NotSoundBuffer)) };
            owner.notify_object = Some(address);
            owner.notify_hold = true;
        }
        give(&mut view, out, address)?;
        Ok(Step::Done(Answer::new(DS_OK)))
    }
}
