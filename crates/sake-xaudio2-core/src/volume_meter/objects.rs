//! 音量メーターのオブジェクトを作る方法と、IUnknown の方法。区画の確保と後片付けは呼ぶ側に頼む。

use sake_num::guid;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Calls, Faces, S_OK};

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// IID_IUnknown。
const IID_IUNKNOWN: [u8; 16] = guid(0x0000_0000_0000_0000_C000_0000_0000_0046);
/// IID_IXAPO。
const IID_IXAPO: [u8; 16] = guid(0xA410_B984_9839_4819_A0BE_2856_AE6B_3ADB);
/// IID_IXAPOParameters。
pub(super) const IID_IXAPOPARAMETERS: [u8; 16] = guid(0x26D9_5C66_80F2_499A_AD54_5AE7_F01C_6D98);

/// 音量メーターの面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// IXAPO。
    Meter,
    /// IXAPOParameters。
    Parameters,
}

/// 外へ頼むこと。
#[derive(Debug)]
pub enum Wanting {
    /// 面の仮想関数の表を持つ区画を作る。答えは番地。
    Make(Face),
    /// 二つの面の区画を空ける。答えは 0。
    Free(Faces),
}

impl Ask for Wanting {
    type Reply = u32;
}

/// 頼みの後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Pending {
    /// IXAPO の区画を作った。次に IXAPOParameters の区画を作る。
    Meter {
        /// 出力先。
        out: u32,
    },
    /// 二つの区画を作った。
    Parameters {
        /// 出力先。
        out: u32,
        /// IXAPO の番地。
        meter: u32,
    },
    /// 放した区画を空けた。
    Freed {
        /// 答える参照の数。
        left: u32,
    },
}

/// 作った区画の番地 `address` を受けて、次へ進む。
fn resumed(mut calls: Calls<'_>, next: Pending, address: u32) -> Result<Step<Wanting, Pending>, Halt> {
    match next {
        Pending::Meter { out } => Ok(Step::Ask(Wanting::Make(Face::Parameters), Pending::Parameters { out, meter: address })),
        Pending::Parameters { out, meter } => {
            calls.guest.write(Va::new(out), &meter.to_le_bytes())?;
            calls.meters.insert(Faces { meter, parameters: address });
            Ok(Step::Done(Answer::new(S_OK)))
        }
        Pending::Freed { left } => Ok(Step::Done(Answer::new(left))),
    }
}

/// [`resumed`] で進める方法を一つ作る。
macro_rules! operation {
    ($(#[$doc:meta])* $name:ident, $args:ty, $start:path) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Calls<'a>;
            type Ask = Wanting;
            type Next = Pending;

            fn start(calls: Calls<'_>, args: $args) -> Result<Step<Wanting, Pending>, Halt> {
                $start(calls, args)
            }

            fn resume(calls: Calls<'_>, next: Pending, address: u32) -> Result<Step<Wanting, Pending>, Halt> {
                resumed(calls, next, address)
            }
        }
    };
}

operation!(
    /// CreateAudioVolumeMeter。xaudio2_8.dll の同じ名前の関数も、ここで動く。
    Create, (Va,), create
);
operation!(
    /// Release。参照が無くなれば二つの面の区画を空ける。
    Release, (ComObject,), release
);

const fn create(_: Calls<'_>, (out,): (Va,)) -> Result<Step<Wanting, Pending>, Halt> {
    Ok(Step::Ask(Wanting::Make(Face::Meter), Pending::Meter { out: out.get() }))
}

fn release(calls: Calls<'_>, (this,): (ComObject,)) -> Result<Step<Wanting, Pending>, Halt> {
    let object = calls.meters.owner(this.0)?;
    let left = calls.meters.held(object)?.meter.release();
    if left != 0 {
        return Ok(Step::Done(Answer::new(left)));
    }
    let Some(parameters) = calls.meters.remove(object) else { return Ok(Step::Done(Answer::new(left))) };
    Ok(Step::Ask(Wanting::Free(Faces { meter: object, parameters }), Pending::Freed { left }))
}

/// QueryInterface。IUnknown と IXAPO は同じポインタ、IXAPOParameters は別のポインタ。
///
/// # 契約
/// - 後: 出力先を NULL にしてから IID を読み、知らないものは E_NOINTERFACE。他は参照を増やしてポインタを書いて S_OK @test(prop_both_faces_answer_queries)
///
/// # Errors
///
/// 音量メーターでなければ [`Halt::Broken`]、出力先か IID に触れなければ [`Halt::Fault`]。
pub fn query_interface(mut calls: Calls<'_>, (this, iid, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let object = calls.meters.owner(this.0)?;
    calls.guest.write(out, &[0; 4])?;
    let wanted = calls.guest.read::<16>(iid)?;
    let held = calls.meters.held(object)?;
    let found = if wanted == IID_IUNKNOWN || wanted == IID_IXAPO {
        object
    } else if wanted == IID_IXAPOPARAMETERS {
        held.parameters
    } else {
        return Ok(Answer::new(E_NOINTERFACE));
    };
    held.meter.add_ref();
    calls.guest.write(out, &found.to_le_bytes())?;
    Ok(Answer::new(S_OK))
}

/// AddRef。
///
/// # 契約
/// - 後: 増えた参照の数 @test(prop_both_faces_answer_queries)
///
/// # Errors
///
/// 音量メーターでなければ [`Halt::Broken`]。
pub fn add_ref(calls: Calls<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(calls.meters.held(this.0)?.meter.add_ref()))
}
