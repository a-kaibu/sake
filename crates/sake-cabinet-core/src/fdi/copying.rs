//! `FDICopy`: 手順 ([`crate::copy`]) の次の一手を、ゲストの関数の呼び出しとメモリの読み書きにする。

use sake_save::Save;
use sake_winapi::args::Flags;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::portable::{CodeAt, SizeT};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use super::cases::CabinetCase;
use super::{Fdi, Unpacked, Unpacker, refused};
use crate::copy::{Act, Call, Job, Load, NOTE, OPEN_FLAGS, OPEN_MODE, Order, PATH_ROOM, Refusal, Reply, SCRATCH, places};

/// FDICopy の呼び出しの途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Copying {
    /// HFDI。
    hfdi: u32,
    /// 手順。
    job: Job,
    /// pfnfdin。
    notify: u32,
    /// pfnfdid (無ければ 0)。
    decrypt: u32,
    /// 呼んだ関数が戻ったら読む所。
    loads: Vec<Load>,
}

/// `FDICopy(hfdi, pszCabinet, pszCabPath, flags, pfnfdin, pfnfdid, pvUser)`。
pub struct Copy;

impl Operation for Copy {
    type Args = (Va, Va, Va, Flags, CodeAt, CodeAt, SizeT);
    type State<'a> = Unpacker<'a>;
    type Ask = Invoke;
    type Next = Copying;

    fn start(mut state: Unpacker<'_>, (hfdi, cabinet, path, _flags, notify, decrypt, user): Self::Args) -> Unpacked<Copying> {
        let hfdi = hfdi.get();
        if hfdi == 0 {
            return Ok(Step::Done(Answer::new(FALSE)));
        }
        state.fdi(hfdi)?;
        let mut open = text(&mut state, path)?;
        let folder_path = open.clone();
        open.extend(text(&mut state, cabinet)?);
        if open.len() >= PATH_ROOM {
            return Err(refused(CabinetCase::LongName));
        }
        let (notify, word) = (notify.at().get(), notify.width());
        let decrypt = decrypt.at().get();
        let job = Job::new(Order { block: hfdi, open, path: path.get(), user: user.0, word, decrypt: decrypt != 0, folder_path });
        advance(state, Copying { hfdi, job, notify, decrypt, loads: Vec::new() }, 0, &[])
    }

    fn resume(mut state: Unpacker<'_>, copying: Copying, returned: Returned) -> Unpacked<Copying> {
        let mut loaded = Vec::with_capacity(copying.loads.len());
        for load in &copying.loads {
            let mut bytes = vec![0; sake_num::host_len(load.len)];
            state.guest.read_into(Va::new(load.at), &mut bytes)?;
            loaded.push(bytes);
        }
        advance(state, copying, returned.value, &loaded)
    }
}

/// ゲストの `at` の文字列。長さが [`PATH_ROOM`] 以上なら扱わない。
fn text(state: &mut Unpacker<'_>, at: Va) -> Result<Vec<u8>, Halt> {
    state.guest.c_string(at, PATH_ROOM)?.ok_or(refused(CabinetCase::LongName))
}

/// 呼ぶ関数と引数。
fn target(fdi: Fdi, copying: &Copying, call: Call) -> (u32, Vec<u32>) {
    let block = copying.hfdi;
    match call {
        Call::Open => (fdi.open, vec![block.wrapping_add(SCRATCH), OPEN_FLAGS, OPEN_MODE]),
        Call::Read { file, at, len } => (fdi.read, vec![file, at, len]),
        Call::Write { file, at, len } => (fdi.write, vec![file, at, len]),
        Call::Close { file } => (fdi.close, vec![file]),
        Call::Seek { file, offset, origin } => (fdi.seek, vec![file, offset, origin]),
        Call::Alloc { size } => (fdi.alloc, vec![size]),
        Call::Free { at } => (fdi.free, vec![at]),
        Call::Notify { kind } => (copying.notify, vec![kind, block.wrapping_add(NOTE)]),
        Call::Decrypt => (copying.decrypt, vec![block.wrapping_add(places(copying.job.word()).decrypt)]),
    }
}

/// 手順を一つ進める。
fn advance(mut state: Unpacker<'_>, mut copying: Copying, value: u32, loaded: &[Vec<u8>]) -> Unpacked<Copying> {
    let fdi = state.fdi(copying.hfdi)?;
    let buffers = state.cabinets.buffers.entry(copying.hfdi).or_default();
    match copying.job.resume(buffers, Reply { value, loaded }) {
        Act::Call { stores, call, loads } => {
            for store in stores {
                state.write(store.at, &store.bytes)?;
            }
            let (target, words) = target(fdi, &copying, call);
            copying.loads = loads;
            let args = words.into_iter().map(Argument::Value).collect();
            Ok(Step::Ask(Invoke { target, args }, copying))
        }
        Act::Done { fault: None } => Ok(Step::Done(Answer::new(TRUE))),
        Act::Done { fault: Some((fault, version)) } => {
            state.report(fdi.erf, [fault.code(), version, 1])?;
            Ok(Step::Done(Answer::new(FALSE)))
        }
        Act::Refused(Refusal::Quantum) => Err(refused(CabinetCase::Quantum)),
    }
}
