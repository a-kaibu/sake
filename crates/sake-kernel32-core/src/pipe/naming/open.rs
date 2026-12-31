//! パイプの名前を開くこと (CreateFile と GetFileAttributes)。

use sake_core::end::Broken;
use sake_winapi::args::{AccessMask, Flags, Number};
use sake_winapi::error::INVALID_HANDLE_VALUE;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Naming, names::Place, names::place, overlong, read_units};
use crate::cases::Kernel32Case;
use crate::error::WinError;
use sake_winapi::encoding::Encoding;
use crate::files::name::separator;
use crate::pipe::flow;
use crate::pipe::make::{OVERLAPPED, tells_existing};
use crate::pipe::rights::Rights;

/// CreateFile で開き方に添える、パイプで測った旗: 属性・FILE_FLAG_BACKUP_SEMANTICS・SECURITY_SQOS_PRESENT とその段階。
const MEASURED_FLAGS: u32 = 0x0200_0000 | 0x001F_0000 | 0x80;

/// FILE_ATTRIBUTE_NORMAL。
const NORMAL: u32 = 0x80;

/// 名前の引数 `name` が二つの区切りで始まるか (装置と他の計算機の名前)。読めない番地は偽。
fn doubled<N: PartialEq + Clone, S: Naming<N> + ?Sized>(state: &mut S, name: Va, chars: Encoding) -> Result<bool, Halt> {
    let mut head = [0; 4];
    let wide = chars == Encoding::Wide;
    let Some(read) = head.get_mut(..if wide { 4 } else { 2 }) else { return Ok(false) };
    match state.guest().read_into(name, read) {
        Ok(()) => {}
        Err(Halt::Fault(_)) => return Ok(false),
        Err(halt) => return Err(halt),
    }
    let [one, two, three, four] = head;
    let units = if wide { [u16::from_le_bytes([one, two]), u16::from_le_bytes([three, four])] } else { [u16::from(one), u16::from(two)] };
    Ok(units.into_iter().all(separator))
}

/// 名前の引数 `name` がパイプの名前ならその名前。
///
/// `\\.\pipe\` か `\\localhost\pipe\` の下ならその名前 (259 より長く `\\?\` でなければ ERROR_PATH_NOT_FOUND)、他は `None`。
fn piped<N: PartialEq + Clone, S: Naming<N> + ?Sized>(state: &mut S, name: Va, chars: Encoding) -> Result<Option<Result<N, WinError>>, Halt> {
    if !doubled(state, name, chars)? {
        return Ok(None);
    }
    let units = read_units(state, name, chars)?;
    Ok(match place(&units) {
        Ok(Place::Pipe(_) | Place::Host(_)) if overlong(&units) => Some(Err(WinError::PATH_NOT_FOUND)),
        Ok(Place::Pipe(parts) | Place::Host(parts)) => Some(Ok(state.key(&parts))),
        Ok(Place::Root(_) | Place::Device(_) | Place::Elsewhere) | Err(_) => None,
    })
}

/// CreateFile の引数のうち、パイプを開くのに使うもの。
#[derive(Clone, Copy, Debug)]
pub struct PipeOpen {
    /// 名前。
    pub name: Va,
    /// 求める権利。
    pub access: AccessMask,
    /// 継承の印。
    pub inherit: bool,
    /// 開き方。
    pub how: Number,
    /// 属性と旗。
    pub flags: Flags,
}

/// パイプの名前を開く CreateFile。パイプの名前でなければ `None`。
///
/// 相手を待っている最初のパイプにつながった端のハンドルを返す (共有は見ない)。開き方が合わなければ
/// ERROR_INVALID_PARAMETER、他は待つパイプの無いエラーで INVALID_HANDLE_VALUE。
///
/// # Errors
///
/// 測っていない旗と権利は扱わない。ハンドルが尽きれば [`Halt`]、読めない名前は [`Halt::Fault`]。
///
/// # 契約
/// - 後: パイプの名前だけを開く @test(a_pipe_name_opens_a_waiting_server)
pub fn open<N: PartialEq + Clone, S: Naming<N> + ?Sized>(state: &mut S, chars: Encoding, asked: PipeOpen) -> Result<Option<Answer>, Halt> {
    let failed = |error| Ok(Some(Answer::fail(error, INVALID_HANDLE_VALUE)));
    let name = match piped(state, asked.name, chars)? {
        Some(Ok(name)) => name,
        Some(Err(error)) => return failed(error),
        None => return Ok(None),
    };
    let Some(existed) = tells_existing(asked.how.0) else { return failed(WinError::INVALID_PARAMETER) };
    let error = if existed { WinError::ALREADY_EXISTS } else { WinError::SUCCESS };
    let overlapped = asked.flags.0 & OVERLAPPED != 0;
    if asked.flags.0 & !(MEASURED_FLAGS | OVERLAPPED) != 0 {
        return Err(Halt::Refused(Kernel32Case::OtherFileAttributes.into()));
    }
    let rights = Rights::asked(asked.access.0).ok_or(Halt::Refused(Kernel32Case::OtherAccess.into()))?;
    match state.pipes().free(&name, rights) {
        Ok(key) => {
            let lamp = state.lamp(overlapped)?;
            let (_, process) = state.caller();
            let own = state.own_pid();
            let pipes = state.pipes();
            let end = pipes.join(key, rights, Some(lamp)).ok_or(Halt::Broken(Broken::State("待っているパイプが無い")))?;
            pipes.claimed(end, own);
            flow::advance(state, key, (process, None))?;
            let handle = state.hand(end, asked.inherit)?;
            Ok(Some(Answer::fail(error, handle.0)))
        }
        Err(error) => failed(error),
    }
}

/// GetFileAttributes の、パイプの名前の答え (パイプの名前でなければ `None`)。
///
/// 相手を待っている最初のパイプにつないですぐ閉じ (サーバーの端は、相手が閉じた段階になる)、FILE_ATTRIBUTE_NORMAL。
///
/// # Errors
///
/// 待っているスレッドを起こせなければ [`Halt`]。
///
/// # 契約
/// - 後: 読めない名前は `None` (ファイルの名前として読むときに答える) @test(a_pipe_name_opens_a_waiting_server)
pub fn look<N: PartialEq + Clone, S: Naming<N> + ?Sized>(state: &mut S, name: Va, chars: Encoding) -> Result<Option<Result<u32, WinError>>, Halt> {
    let name = match piped(state, name, chars) {
        Ok(Some(Ok(name))) => name,
        Ok(Some(Err(error))) => return Ok(Some(Err(error))),
        Ok(None) | Err(Halt::Fault(_)) => return Ok(None),
        Err(halt) => return Err(halt),
    };
    let (_, process) = state.caller();
    let own = state.own_pid();
    let pipes = state.pipes();
    match pipes.free(&name, Rights::READ_ATTRIBUTES) {
        Ok(key) => {
            let end = pipes.join(key, Rights::READ_ATTRIBUTES, None).ok_or(Halt::Broken(Broken::State("待っているパイプが無い")))?;
            pipes.claimed(end, own);
            flow::advance(state, key, (process, None))?;
            flow::close(state, process, end)?;
            Ok(Some(Ok(NORMAL)))
        }
        Err(error) => Ok(Some(Err(error))),
    }
}
