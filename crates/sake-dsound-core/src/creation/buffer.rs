//! CreateSoundBuffer — 実機の行列 (dsound.golden)。
//!
//! - 一次: bytes 0・形式 NULL でだけ作れる。形式や大きさを足すと出力先に触れずに E_INVALIDARG
//! - 二次: 形式が要る・大きさ 0 は出力先に触れずに E_INVALIDARG (guest/dsoundwidth.golden)・制御のフラグは通る
//! - 協調レベルを据えなくても作れる (csb-nocoop)

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::portable::{DsBufferDescAt, WordOut};
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::desc::{Algorithm, Desc, DescShape, PRIMARYBUFFER, Fallback, Verdict, algorithm_of, buffer8, algorithm_place, desc_shape_at, verdict};
use super::flags::{Asked, Refusal, Sized, effect_refusal, flag_refusal};
use super::{Shape, new_buffer, place};
use crate::buffer::formats::{Primary, described, read_wave};
use crate::cases::DsoundCase;
use crate::com::{Face, Lifecycle, kind_of, retain};
use crate::device::{Devices, ready_device};
use crate::frame::FrameLen;
use crate::object::{Kind, Object, Version};
use crate::result::{CLASS_E_NOAGGREGATION, DS_OK, E_INVALIDARG, E_NOTIMPL};
use crate::state::Buffer;
use crate::wave::{self, Pcm, Wave};

/// 一次バッファの作ったときの周波数 — 実機は 22050 Hz・2 チャンネル・8 ビット (guest/dsound8.golden の primary-format)。
const PRIMARY_RATE: u32 = 22050;
/// 一次バッファの作ったときのチャンネル数。
const PRIMARY_CHANNELS: u16 = 2;
/// 一次バッファの作ったときのビットの数。
const PRIMARY_BITS: u16 = 8;
/// 一次バッファの GetCaps の大きさ — 実機は形式に依らず 0x8000 (guest/dsound8.golden の primary-caps)。
const PRIMARY_BYTES: u32 = 0x8000;
/// 扱わない使い方の失敗。
fn refused(case: DsoundCase) -> Halt {
    Halt::Refused(case.into())
}

/// これから作るバッファ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Plan {
    /// 装置。
    pub device: u32,
    /// 呼ばれたオブジェクト。
    pub this: u32,
    /// 版。
    pub version: Version,
    /// DSBCAPS の旗。
    pub flags: u32,
    /// バイト数。
    pub bytes: FrameLen,
    /// 形式。
    pub wave: Wave,
    /// 一次バッファか。
    pub primary: bool,
    /// 頼まれた算法を使えないことの知らせ方。
    pub fallback: Fallback,
    /// データの番地 (一次バッファは持たない)。
    pub memory: Option<u32>,
    /// 番地を書く先。
    pub out: WordOut,
}

/// 頼みの後の一手。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Making {
    /// データの領域を確保した。
    Allocated(Plan),
    /// 仮想関数の表の区画を作った。
    Faced(Plan),
}

/// 出力先に `pointer` を書く。
///
/// # Errors
///
/// 書けなければ拒む。
pub(super) fn give(view: &mut Devices<'_>, out: WordOut, pointer: u32) -> Result<(), Halt> {
    refuse_fault(view.guest.write(out.at(), &out.encoded(pointer)), DsoundCase::UnwritableOut)
}

/// 装置の版。
fn version_of(view: &Devices<'_>, device: u32) -> Result<Version, Halt> {
    match kind_of(view.objects, device)? {
        Kind::Device(device) => Ok(device.version),
        Kind::DeviceUnknown { .. } | Kind::Buffer(_) | Kind::BufferUnknown { .. } | Kind::Notify { .. } | Kind::NotifyUnknown { .. } => Err(refused(DsoundCase::NotDevice)),
    }
}

/// 記述の形式。出力先に NULL を書いて断る値の形式は `Err`。
fn wave_of(view: &mut Devices<'_>, out: WordOut, wfx: u32) -> Result<Result<Wave, u32>, Halt> {
    let given = read_wave(&mut view.guest, Va::new(wfx))?;
    let answer = match wave::verdict(given.head()) {
        wave::Verdict::Direct => return Ok(Ok(given.kept())),
        wave::Verdict::Invalid => return Ok(Err(E_INVALIDARG)),
        wave::Verdict::Crowded | wave::Verdict::Narrowed => E_INVALIDARG,
        wave::Verdict::Foreign => E_NOTIMPL,
        wave::Verdict::Unmeasured => return Err(refused(DsoundCase::UnmeasuredFormat)),
    };
    give(view, out, 0)?;
    Ok(Err(answer))
}

/// CreateSoundBuffer の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// 呼ばれたオブジェクト。
    pub this: u32,
    /// 装置。
    pub device: u32,
    /// DSBUFFERDESC。
    pub desc: DsBufferDescAt,
    /// 番地を書く先。
    pub out: WordOut,
}

/// 旗を断る答えを返し、決まりに従って出力先に NULL を書く。
fn told(view: &mut Devices<'_>, out: WordOut, refusal: Refusal) -> Result<Result<Plan, u32>, Halt> {
    match refusal {
        Refusal::Untouched(answer) => Ok(Err(answer)),
        Refusal::Cleared(answer) => {
            give(view, out, 0)?;
            Ok(Err(answer))
        }
    }
}

/// 記述を読んで作るバッファを決める。答えが決まるものは `Err`。
///
/// # Errors
///
/// 読めない記述、測っていない大きさ・形式、大きすぎるバッファなら拒む。
///
/// # 契約
/// - 後: 実機の行列通りに、作るものか断りの答え @test(prop_descriptions_are_planned_or_refused) @test(sake::guests dsdesc::the_default_host_matches_windows) @test(sake::guests dsdesc7::the_default_host_matches_windows) @test(sake::guests dsformat::the_default_host_matches_windows)
pub fn plan(view: &mut Devices<'_>, Request { this, device, desc, out }: Request) -> Result<Result<Plan, u32>, Halt> {
    let version = version_of(view, device)?;
    let (width, desc) = (desc.width(), desc.at());
    let size = u32::from_le_bytes(refuse_fault(view.guest.read(desc), DsoundCase::UnreadableArgs)?);
    let shape = match desc_shape_at(width, size) {
        Desc::Taken(shape) => shape,
        Desc::Refused => return Ok(Err(E_INVALIDARG)),
        Desc::Unmeasured => return Err(refused(DsoundCase::BufferDescSize)),
    };
    let [_size, flags, bytes, _reserved, wfx] = refuse_fault(view.guest.words::<5>(desc), DsoundCase::UnreadableArgs)?;
    if let Some(refusal) = flag_refusal(Asked { version, shape, flags }) {
        return told(view, out, refusal);
    }
    let algorithm = match shape {
        DescShape::Short => Algorithm::Default,
        DescShape::WithAlgorithm => algorithm_of(&refuse_fault(view.guest.read(desc.wrapping_add(algorithm_place(width))), DsoundCase::UnreadableArgs)?),
    };
    let fallback = match verdict(flags, algorithm) {
        Verdict::Accept(fallback) => fallback,
        Verdict::Invalid => {
            give(view, out, 0)?;
            return Ok(Err(E_INVALIDARG));
        }
    };
    let primary = flags & PRIMARYBUFFER != 0;
    if !described(Primary(primary), bytes, Va::new(wfx)) {
        return Ok(Err(E_INVALIDARG));
    }
    let wave = if primary {
        Wave::pcm(Pcm { rate: PRIMARY_RATE, channels: PRIMARY_CHANNELS, bits: PRIMARY_BITS })
    } else {
        match wave_of(view, out, wfx)? {
            Ok(wave) => wave,
            Err(answer) => return Ok(Err(answer)),
        }
    };
    if !primary && let Some(refusal) = effect_refusal(Sized { flags, bytes, rate: wave.rate, align: wave.align }) {
        return told(view, out, refusal);
    }
    let bytes = FrameLen::covering(if primary { PRIMARY_BYTES } else { bytes }, wave.align).ok_or(refused(DsoundCase::SoundBufferTooLarge))?;
    Ok(Ok(Plan { device, this, version, flags, bytes, wave, primary, fallback, memory: None, out }))
}

/// 装置 `device` が生きている間の一次バッファ。
fn primary_of(view: &Devices<'_>, device: u32) -> Option<u32> {
    view.objects.iter().find_map(|(at, object)| matches!(&object.kind, Kind::Buffer(buffer) if buffer.primary == Some(device)).then_some(*at))
}

/// 版とバッファの種類の表を頼む。
pub(super) const fn face_of(version: Version, primary: bool) -> Face {
    if buffer8(version, primary) { Face::Buffer8 } else { Face::Buffer }
}

/// 作るものからバッファを組み立てる。装置に残した一次バッファの状態があれば、引き継ぐ。
fn build(view: &mut Devices<'_>, plan: &Plan) -> Buffer {
    let memory = plan.memory.map(|base| (base, plan.bytes.get()));
    let shape = Shape { version: plan.version, flags: plan.flags, bytes: plan.bytes, wave: plan.wave.clone(), primary: plan.primary.then_some(plan.device), memory, fallback: plan.fallback };
    let buffer = new_buffer(shape);
    if plan.primary
        && let Some(Object { kind: Kind::Device(owner), .. }) = view.objects.get_mut(&plan.this)
        && let Some(kept) = owner.primary_kept.take()
    {
        return Buffer { version: plan.version, flags: plan.flags, notify_object: None, notify_hold: false, notify_service: None, ..*kept };
    }
    buffer
}

/// `CreateSoundBuffer`。
///
/// # 契約
/// - 拒む: DirectSound のオブジェクトでない、読めない記述か形式、測っていない記述、大きすぎるバッファ、書けない出力先なら `Halt` @test(prop_descriptions_are_planned_or_refused)
/// - 後: 実機の行列どおり一次・二次バッファを作る。二次の長さはフレームの倍数に伸ばす @test(sake::guests dsodd::the_default_host_matches_windows)。装置の一次バッファは一つで、生きている間は同じオブジェクトの参照が増える @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub struct CreateSoundBuffer;

/// 作るバッファの表の区画を頼む。
const fn ask_face(plan: Plan) -> Step<Lifecycle, Making> {
    Step::Ask(Lifecycle::New(face_of(plan.version, plan.primary)), Making::Faced(plan))
}

impl Operation for CreateSoundBuffer {
    type Args = (ComObject, DsBufferDescAt, WordOut, ComObject);
    type State<'a> = Devices<'a>;
    type Ask = Lifecycle;
    type Next = Making;

    fn start(mut view: Devices<'_>, (this, desc, out, outer): Self::Args) -> Result<Step<Lifecycle, Making>, Halt> {
        let device = match ready_device(view.objects, this.0)? {
            Ok(device) => device,
            Err(answer) => return Ok(Step::Done(Answer::new(answer))),
        };
        if outer.0 != 0 {
            return Ok(Step::Done(Answer::new(CLASS_E_NOAGGREGATION)));
        }
        if out.at().get() == 0 {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        let plan = match plan(&mut view, Request { this: this.0, device, desc, out })? {
            Ok(plan) => plan,
            Err(answer) => return Ok(Step::Done(Answer::new(answer))),
        };
        if plan.primary {
            if let Some(made) = primary_of(&view, plan.this) {
                retain(view.objects, made)?;
                give(&mut view, out, made)?;
                return Ok(Step::Done(Answer::new(DS_OK)));
            }
            return Ok(ask_face(plan));
        }
        Ok(Step::Ask(Lifecycle::Allocate(plan.bytes.get()), Making::Allocated(plan)))
    }

    fn resume(mut view: Devices<'_>, next: Making, address: u32) -> Result<Step<Lifecycle, Making>, Halt> {
        match next {
            Making::Allocated(mut plan) => {
                // 8 ビットの PCM の無音は 0x80 (guest/dsoundrandom.golden の lock の holds)。
                if plan.wave.bits == 8 {
                    let len = usize::try_from(plan.bytes.get()).map_err(|_wide| refused(DsoundCase::SoundBufferTooLarge))?;
                    refuse_fault(view.guest.write(Va::new(address), &vec![0x80; len]), DsoundCase::UnwritableOut)?;
                }
                plan.memory = Some(address);
                Ok(ask_face(plan))
            }
            Making::Faced(plan) => {
                let buffer = build(&mut view, &plan);
                place(view.objects, address, buffer);
                give(&mut view, plan.out, address)?;
                Ok(Step::Done(Answer::new(plan.fallback.created())))
            }
        }
    }
}
