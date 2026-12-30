//! 書く面の方法を順に呼ぶ。

use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer, Halt, Step};

use super::pixels::store;
use super::{After, Job, Loading, Math, Need, Next, copy};
use crate::calls::outside::INVALIDCALL;
use crate::calls::{method, read_words, refused};
use crate::cases::D3dx9Case;

/// D3DLOCK_NOSYSLOCK。
const NOSYSLOCK: u32 = 0x800;
/// IUnknown の表の AddRef の欄。
pub(super) const ADD_REF: u32 = 1;
/// IUnknown の表の Release の欄。
pub(super) const RELEASE: u32 = 2;
/// IDirect3DSurface9 の表の GetDesc の欄。
pub(super) const GET_DESC: u32 = 12;
/// IDirect3DSurface9 の表の LockRect の欄。
pub(super) const LOCK_RECT: u32 = 13;
/// IDirect3DSurface9 の表の UnlockRect の欄。
pub(super) const UNLOCK_RECT: u32 = 14;
/// D3DSURFACE_DESC のバイト数。
pub(super) const DESC_BYTES: usize = 32;

/// 面の形と、書く矩形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Target {
    /// 面の形式。
    pub(super) format: u32,
    /// 書く矩形 (左・上・右・下)。
    pub(super) rect: [u32; 4],
}

/// ロックした面の行の間のバイト数と先頭の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Locked {
    /// 行の間のバイト数。
    pub pitch: u32,
    /// 先頭の番地。
    pub bits: u32,
}

/// 呼んで戻りを待っている方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// GetDesc。
    Described,
    /// LockRect。
    Locked {
        /// 書く先。
        target: Target,
    },
    /// AddRef。
    Held {
        /// 書く先。
        target: Target,
        /// ロックした所。
        locked: Locked,
    },
    /// 最後のエラーを置く。
    Noted {
        /// 書く先。
        target: Target,
        /// ロックした所。
        locked: Locked,
    },
    /// UnlockRect。
    Unlocked {
        /// 頼みの答え。
        answer: u32,
    },
    /// Release。
    Released {
        /// 頼みの答え。
        answer: u32,
    },
}

/// `object` の方法 `number` の呼び出し。
pub(super) fn invoke(state: &mut Math<'_>, object: u32, number: u32, rest: Vec<Argument>) -> Result<Invoke, Halt> {
    let target = method(&mut state.guest, object, number)?;
    let mut args = vec![Argument::Value(object)];
    args.extend(rest);
    Ok(Invoke { target, args })
}

/// 戻った中身の `block` 番目の `at` 語目。
pub(super) fn word(reply: &Returned, block: usize, at: usize) -> Result<u32, Halt> {
    let bytes = reply.blocks.get(block).and_then(|block| block.as_chunks::<4>().0.get(at));
    bytes.map(|bytes| u32::from_le_bytes(*bytes)).ok_or(Halt::Broken(Broken::State("面に渡した中身が戻っていない")))
}

/// 面の形を聞くところから始める。
pub(super) fn begin(mut state: Math<'_>, job: Job) -> Next {
    let call = invoke(&mut state, job.request.surface, GET_DESC, vec![Argument::Block(vec![0; DESC_BYTES])])?;
    Ok(Step::Ask(Need::Call(call), Loading::Surface(job, Stage::Described)))
}

/// 次の方法を呼んで `stage` で待つ。
fn call(mut state: Math<'_>, job: Job, number: u32, rest: Vec<Argument>, stage: Stage) -> Next {
    let call = invoke(&mut state, job.request.surface, number, rest)?;
    Ok(Step::Ask(Need::Call(call), Loading::Surface(job, stage)))
}

/// 読み込みが `answer` で終わった。
fn finish(state: Math<'_>, after: After, answer: u32) -> Next {
    match after {
        After::Answer => Ok(Step::Done(Answer::new(answer))),
        After::Surface(tail) => copy::loaded(state, tail, answer),
    }
}

/// `job` の待っていた方法が戻った続き。
///
/// # 契約
/// - 拒む: 渡した中身が戻っていないか、方法の番地を読めなければ止める。ロックできない面は `UnlockableSurface`
/// - 後: 次の方法の呼び出しか、頼みの答え @test(tests::the_surface_is_locked_written_and_released)
pub(super) fn returned(mut state: Math<'_>, job: Job, stage: Stage, reply: &Returned) -> Next {
    match stage {
        Stage::Described => {
            // GetDesc の失敗は見ない (渡した中身は 0 のまま)。
            let [format, width, height] = [word(reply, 0, 0)?, word(reply, 0, 6)?, word(reply, 0, 7)?];
            let rect = if job.request.to.get() == 0 { [0, 0, width, height] } else { read_words(&mut state.guest, job.request.to)? };
            let [left, top, right, bottom] = rect;
            if left > right || top > bottom || right > width || bottom > height {
                return finish(state, job.after, INVALIDCALL);
            }
            // 面の全体を書くときは、矩形を渡されていても NULL でロックする。
            let given = if rect == [0, 0, width, height] { Argument::Value(0) } else { Argument::Block(rect.iter().flat_map(|side| side.to_le_bytes()).collect()) };
            let args = vec![Argument::Block(vec![0; 8]), given, Argument::Value(NOSYSLOCK)];
            call(state, job, LOCK_RECT, args, Stage::Locked { target: Target { format, rect } })
        }
        Stage::Locked { target } => {
            if reply.value.cast_signed() < 0 {
                // 実機は一時の面を作って写し直す。
                return Err(refused(D3dx9Case::UnlockableSurface));
            }
            let locked = Locked { pitch: word(reply, 0, 0)?, bits: word(reply, 0, 1)? };
            call(state, job, ADD_REF, Vec::new(), Stage::Held { target, locked })
        }
        // 実機は面をロックできると、最後のエラーに ERROR_MOD_NOT_FOUND を残す (guest/d3dxloadfile.golden)。
        Stage::Held { target, locked } => Ok(Step::Ask(Need::Note(WinError::MOD_NOT_FOUND), Loading::Surface(job, Stage::Noted { target, locked }))),
        Stage::Noted { target, locked } => {
            let answer = store(&mut state, &job, target, locked)?;
            call(state, job, UNLOCK_RECT, Vec::new(), Stage::Unlocked { answer })
        }
        Stage::Unlocked { answer } => call(state, job, RELEASE, Vec::new(), Stage::Released { answer }),
        Stage::Released { answer } => finish(state, job.after, answer),
    }
}
