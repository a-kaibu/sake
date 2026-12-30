//! 開いたファイルの情報を読み書きする関数 (`mmioGetInfo`・`mmioSetInfo`) と、手続きを据える関数。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Flags, Fourcc, MmioHandle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use super::procs::{DISK, Installation, MEMORY, Request};
use super::table::{Hmmio, Mmio};
use super::{File, INFO_WORDS, MmioCase};
use super::want::DONE;

#[cfg(test)]
mod tests;

/// MMSYSERR_INVALHANDLE。
pub const INVALID_HANDLE: u32 = 5;

/// ゲストのメモリと mmio の状態を借りる状態。
pub struct Handling<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// mmio の状態。
    pub mmio: &'a mut Mmio,
}

/// 答え `value`。`first` ならプロセスで初めての呼び出しなので、最後のエラーを 0 にする。
const fn used(first: bool, value: u32) -> Answer {
    Answer { error: if first { Some(WinError::SUCCESS) } else { None }, ..Answer::new(value) }
}

/// 番号 `handle` の、開いたファイル。
fn found(mmio: &Mmio, handle: MmioHandle) -> Result<Option<super::table::Opened>, Halt> {
    mmio.opened(Hmmio(handle.0)).map_err(|case| Halt::Refused(case.into()))
}

/// 測った旗の無い関数の旗。
fn unflagged(flags: Flags) -> Result<(), Halt> {
    if flags.0 == 0 { Ok(()) } else { Err(Halt::Refused(MmioCase::OtherMmioFlags.into())) }
}

/// mmioGetInfo。
///
/// # 契約
/// - 拒む: 0 でない旗、渡したことの無い番号、書けない MMIOINFO
/// - 後: ファイルの状態を MMIOINFO に書いて 0。NULL と閉じた番号は何も書かずに 5 @test(prop_info_round_trips) @test(sake::guests mmiowrite::the_default_host_matches_windows)
///
/// # Errors
///
/// 扱わない使い方。
pub fn get_info(mut state: Handling<'_>, (handle, info, flags): (MmioHandle, Va, Flags)) -> Result<Answer, Halt> {
    unflagged(flags)?;
    let first = state.mmio.first_use();
    let Some(found) = found(state.mmio, handle)? else { return Ok(used(first, INVALID_HANDLE)) };
    let mut bytes = Vec::new();
    for word in found.file.words(handle.0) {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    refuse_fault(state.guest.write(info, &bytes), MmioCase::UnwritableMmioInfo)?;
    Ok(used(first, DONE))
}

/// mmioSetInfo。
///
/// # 契約
/// - 拒む: 0 でない旗、渡したことの無い番号、読めない MMIOINFO
/// - 後: 呼び手の進めた欄 ([`File::take`]) を取り込んで 0。NULL と閉じた番号は 5 @test(prop_info_round_trips) @test(sake::guests mmiowrite::the_default_host_matches_windows)
///
/// # Errors
///
/// 扱わない使い方。
pub fn set_info(mut state: Handling<'_>, (handle, info, flags): (MmioHandle, Va, Flags)) -> Result<Answer, Halt> {
    unflagged(flags)?;
    let first = state.mmio.first_use();
    let Some(mut found) = found(state.mmio, handle)? else { return Ok(used(first, INVALID_HANDLE)) };
    let words = refuse_fault(state.guest.words::<INFO_WORDS>(info), MmioCase::UnreadableMmioInfo)?;
    found.file.take(&File::from_words(words));
    state.mmio.keep(Hmmio(handle.0), found);
    Ok(used(first, DONE))
}

/// winmm の中の 'MEM ' か 'DOS ' の手続きの番地を尋ねる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltIn {
    /// 'MEM ' の手続きか ('DOS ' でなく)。
    pub memory: bool,
}

impl Ask for BuiltIn {
    type Reply = u32;
}

/// mmioInstallIOProcA と mmioInstallIOProcW (手続きの表は一つ)。
///
/// # 契約
/// - 拒む: 測っていない旗
/// - 後: 据えれば渡した手続き (NULL は据えずに NULL)、外せば外した手続き、探せば新しい手続きか winmm の中の 'DOS '・'MEM ' の手続き ([`BuiltIn`])、無ければ NULL @test(prop_install_answers) @test(sake::guests mmioproc::the_default_host_matches_windows)
pub struct InstallProcedure;

impl Operation for InstallProcedure {
    type Args = (Fourcc, Va, Flags);
    type State<'a> = &'a mut Mmio;
    type Ask = BuiltIn;
    /// プロセスで初めての呼び出しか。
    type Next = bool;

    fn start(mmio: &mut Mmio, (code, procedure, flags): Self::Args) -> Result<Step<BuiltIn, bool>, Halt> {
        let request = Request::of(flags.0).ok_or(Halt::Refused(MmioCase::OtherMmioFlags.into()))?;
        let first = mmio.first_use();
        let answer = match request {
            Request::Nothing => 0,
            Request::Install => {
                if procedure.get() != 0 {
                    mmio.procedures.install(Installation { code: code.0, procedure: procedure.get() });
                }
                procedure.get()
            }
            Request::Remove => mmio.procedures.remove(code.0).absent(Absent::NotFound, 0),
            Request::Find => match mmio.procedures.find(code.0) {
                Some(found) => found,
                None if code.0 == DISK || code.0 == MEMORY => return Ok(Step::Ask(BuiltIn { memory: code.0 == MEMORY }, first)),
                None => 0,
            },
        };
        Ok(Step::Done(used(first, answer)))
    }

    fn resume(_: &mut Mmio, first: bool, built_in: u32) -> Result<Step<BuiltIn, bool>, Halt> {
        Ok(Step::Done(used(first, built_in)))
    }
}
