//! 名前の無いパイプと名前のあるパイプを作ること・開くこと (kernel32 の CreatePipe・CreateNamedPipeA・CreateNamedPipeW と、
//! パイプの名前の CreateFile・GetFileAttributes)。
//!
//! 引数・名前・同じ名前の二つ目以降の答えは Windows 実機 guest/npname.golden、つながりは guest/npstate.golden。

pub mod names;
pub mod open;
pub mod waits;

#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_mem::guest::host_len;
use sake_winapi::args::{DataLength, Flags, Handle, Millis, Number};
use sake_winapi::error::INVALID_HANDLE_VALUE;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{HandleOut, SecurityIn};
use sake_winapi::security::inherits;
use sake_winapi::step::{Answer, Halt};

use crate::cases::Kernel32Case;
use crate::error::WinError;
use sake_winapi::encoding::Encoding;
use crate::files::name::MAX_PATH_CHARS;
use crate::files::names::NamePage;
use crate::pipe::calls::Calls;
use crate::pipe::flow;
use crate::pipe::info::{NOWAIT, READ_MESSAGE, room};
use crate::pipe::link::{Built, Link, Mode};
use crate::pipe::make::{Asked, FIRST, LOCAL, MESSAGE, OVERLAPPED, Refused, refused};
use crate::pipe::rights::{Rights, Ways};
use crate::pipe::table::types::{Family, Lamp};
use crate::sync::EndKey;
use crate::word::TRUE;
use names::{Parts, Place, exact, place};

/// 名前の長さの上限を超えると分かった名前を読む長さ (guest/npopen.golden の long.* は 300 まで測った)。
const LONGEST_MEASURED: usize = 300;

/// ERROR_PRIVILEGE_NOT_HELD: 監査の記録を変える権利が無い。
const PRIVILEGE_NOT_HELD: WinError = WinError::code::<1314>();

/// CreateNamedPipe の待つ時間が 0 のときの時間。
pub const DEFAULT_PATIENCE: u32 = 50;

/// パイプを作り開く関数の触る状態。
pub trait Naming<N: PartialEq + Clone>: Calls<N> {
    /// ゲストのメモリ。
    fn guest(&mut self) -> Guest<'_>;

    /// ANSI 版の関数が名前を読むコードページ。
    fn name_page(&self) -> NamePage;

    /// ANSI の名前のバイトを UTF-16 の単位にする。道筋として読めない名前は空。
    ///
    /// # Errors
    ///
    /// 扱わない文字があれば [`Halt`]。
    fn decoded(&self, bytes: &[u8]) -> Result<Vec<u16>, Halt>;

    /// 名前の部分から、大文字と小文字の違いを除いた表の鍵を作る。
    fn key(&self, parts: &Parts) -> N;

    /// 端の合図。非同期の端はシグナルでなく、同期の端はシグナル。
    ///
    /// # Errors
    ///
    /// 作れなければ [`Halt`]。
    fn lamp(&mut self, overlapped: bool) -> Result<Lamp, Halt>;

    /// 自分のプロセスの番号。
    fn own_pid(&self) -> u32;

    /// `end` を指し、継承の印が `inherit` の新しいハンドル。
    ///
    /// # Errors
    ///
    /// ハンドルが尽きれば [`Halt`]。
    fn hand(&mut self, end: EndKey, inherit: bool) -> Result<Handle, Halt>;
}

/// 名前 `units` が MAX_PATH の上限に掛かるか。`\\?\` の名前は掛からない。
fn overlong(units: &[u16]) -> bool {
    units.len() > MAX_PATH_CHARS && !exact(units)
}

/// A 版か W 版の関数の、パイプを指す名前の引数 `name` を UTF-16 の単位で読む。
///
/// # Errors
///
/// NULL の名前と、測った長さ (300) を超える名前と、文字にできない名前は扱わない。読めなければ [`Halt::Fault`]。
///
/// # 契約
/// - 後: 終わりの 0 を含めない単位 @test(a_name_is_read_in_both_forms)
pub fn read_units<N: PartialEq + Clone, S: Naming<N> + ?Sized>(state: &mut S, name: Va, chars: Encoding) -> Result<Vec<u16>, Halt> {
    if name.get() == 0 {
        return Err(Halt::Refused(Kernel32Case::NullName.into()));
    }
    let limit = LONGEST_MEASURED.saturating_add(1);
    let too_long = || Halt::Refused(Kernel32Case::NameOverMaxPath.into());
    if chars == Encoding::Wide {
        return state.guest().wide_string(name, limit)?.ok_or_else(too_long);
    }
    let bytes = state.guest().c_string(name, limit)?.ok_or_else(too_long)?;
    state.decoded(&bytes)
}

/// CreateNamedPipe の引数。
pub type NewPipe = (Va, Flags, Flags, Number, DataLength, DataLength, Millis, SecurityIn);

/// `CreateNamedPipeA(名前, 開き方, 作り, 数, 書く側の大きさ, 読む側の大きさ, 待つ時間, SECURITY_ATTRIBUTES)`。
///
/// # Errors
///
/// [`create`] の拒むもの。
///
/// # 契約
/// - 後: 名前を既定の ANSI コードページで読む [`create`] @test(a_name_is_read_in_both_forms)
pub fn create_named_pipe_a<N: PartialEq + Clone, S: Naming<N> + ?Sized>(state: &mut S, args: NewPipe) -> Result<Answer, Halt> {
    create(state, Encoding::Ansi, args)
}

/// `CreateNamedPipeW(名前, 開き方, 作り, 数, 書く側の大きさ, 読む側の大きさ, 待つ時間, SECURITY_ATTRIBUTES)`。
///
/// # Errors
///
/// [`create`] の拒むもの。
///
/// # 契約
/// - 後: 名前を UTF-16 で読む [`create`] @test(a_name_is_read_in_both_forms)
pub fn create_named_pipe_w<N: PartialEq + Clone, S: Naming<N> + ?Sized>(state: &mut S, args: NewPipe) -> Result<Answer, Halt> {
    create(state, Encoding::Wide, args)
}

/// 相手を待つパイプを作ってサーバーの端のハンドルを返す。
///
/// 最後のエラーは、新しい名前なら 0、もうある名前なら ERROR_ALREADY_EXISTS (向きの他の作りと数は最初のパイプのまま)。
/// 断る順は、引数、名前、数、向き。
fn create<N: PartialEq + Clone, S: Naming<N> + ?Sized>(state: &mut S, chars: Encoding, (name, open, mode, most, out_size, in_size, timeout, security): NewPipe) -> Result<Answer, Halt> {
    let failed = |error| Ok(Answer::fail(error, INVALID_HANDLE_VALUE));
    if let Some(refused) = refused(Asked { open: open.0, mode: mode.0, most: most.0 }) {
        return failed(match refused {
            Refused::Parameter => WinError::INVALID_PARAMETER,
            Refused::Privilege => PRIVILEGE_NOT_HELD,
        });
    }
    let inherit = !security.is_null() && inherits(state.guest(), security)?;
    if name.get() == 0 {
        return failed(WinError::PATH_NOT_FOUND);
    }
    let units = read_units(state, name, chars)?;
    if units.is_empty() || overlong(&units) {
        return failed(WinError::PATH_NOT_FOUND);
    }
    let name = match place(&units).map_err(|case| Halt::Refused(case.into()))? {
        Place::Pipe(parts) => state.key(&parts),
        Place::Host(_) | Place::Root(_) | Place::Elsewhere => return failed(WinError::INVALID_NAME),
        Place::Device(true) => return failed(WinError::PATH_NOT_FOUND),
        Place::Device(false) => return failed(WinError::FILE_NOT_FOUND),
    };
    let ways = Ways { inward: open.0 & 1 != 0, outward: open.0 & 2 != 0 };
    let before = match state.pipes().room_for(&name, open.0 & FIRST != 0, ways).map_err(Halt::Broken)? {
        Ok(before) => before,
        Err(error) => return failed(error),
    };
    let overlapped = open.0 & OVERLAPPED != 0;
    let message = mode.0 & MESSAGE != 0;
    let lamp = state.lamp(overlapped)?;
    let own = state.own_pid();
    let pipes = state.pipes();
    let family = match before {
        // 測ったのは、メッセージのパイプの名前にバイトのパイプを足すこと。
        Some(family) if message && !family.message => return Err(Halt::Refused(Kernel32Case::MessagePipeAfterBytes.into())),
        Some(family) => family,
        None => Family { number: pipes.fresh(), message, local: mode.0 & LOCAL != 0, inward: ways.inward, outward: ways.outward, most: most.0, patience: if timeout.0 == 0 { DEFAULT_PATIENCE } else { timeout.0 } },
    };
    let way = Mode { message: mode.0 & READ_MESSAGE != 0, nowait: mode.0 & NOWAIT != 0 };
    let link = Link::new(Built { message: family.message, rooms: [host_len(in_size.0), host_len(out_size.0)], mode: way, serial: !overlapped });
    let end = pipes.serve(link, family, Some(name.clone()), [out_size.0, in_size.0], (Rights::served(ways), Some(lamp)));
    pipes.claimed(end, own);
    flow::stir(state, &name)?;
    let handle = state.hand(end, inherit)?;
    let error = if before.is_some() { WinError::ALREADY_EXISTS } else { WinError::SUCCESS };
    Ok(Answer::fail(error, handle.0))
}

/// `CreatePipe(hReadPipe, hWritePipe, lpPipeAttributes, nSize)`: 空のパイプの読む端と書く端のハンドルを書いて TRUE。
///
/// # Errors
///
/// 読めない SECURITY_ATTRIBUTES か書けない番地は [`Halt::Fault`]、ハンドルが尽きれば [`Halt`]。
///
/// # 契約
/// - 後: 置ける量が大きさ (0 なら 4096) のパイプの二つの端 @test(a_nameless_pipe_hands_out_two_ends)
pub fn create_pipe<N: PartialEq + Clone, S: Naming<N> + ?Sized>(state: &mut S, (read_at, write_at, attributes, size): (HandleOut, HandleOut, SecurityIn, DataLength)) -> Result<Answer, Halt> {
    let inherit = !attributes.is_null() && inherits(state.guest(), attributes)?;
    let size = room(size.0);
    let own = state.own_pid();
    let pipes = state.pipes();
    let family = pipes.nameless();
    // 書く端は、作った時からつながっているクライアントの端になる。
    let link = Link::new(Built { message: false, rooms: [host_len(size), 0], mode: Mode::default(), serial: true });
    let read = pipes.serve(link, family, None, [size; 2], (Rights::READ_END, None));
    let key = pipes.joined(read).map(|(key, ..)| key);
    let write = key.and_then(|key| pipes.join(key, Rights::WRITE_END, None)).ok_or(Halt::Broken(Broken::State("作ったパイプが無い")))?;
    for end in [read, write] {
        state.pipes().claimed(end, own);
    }
    for (at, end) in [(read_at, read), (write_at, write)] {
        let handle = state.hand(end, inherit)?;
        state.guest().write(at.at(), &at.encoded(handle.0))?;
    }
    Ok(Answer::new(TRUE))
}
