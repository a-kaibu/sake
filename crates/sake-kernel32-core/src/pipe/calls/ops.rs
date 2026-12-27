//! パイプの端の関数: つなぐ・切る・覗く・往復する・読み方を変える・問い合わせる (Windows 実機 guest/npstate.golden・
//! guest/npmessage.golden・guest/procmisc.golden)。段階ごとの答えは [`super::super::link`] が決める。

use core::marker::PhantomData;

use sake_num::Clamped as _;
use sake_winapi::args::{DataLength, Flags, Handle};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::wait::{Wait, Woken};

use crate::cases::Kernel32Case;
use crate::error::{Side as Touch, WinError};
use crate::handles::Object;
use crate::notice::{self, Sheet};
use crate::sync::EndKey;
use crate::word::{FALSE, TRUE};

use super::super::info::mode_of;
use super::super::link::{Side, Work};
use super::super::rights::Rights;
use super::super::table::types::{Asked, Notice, Outs};
use super::{Calls, Stepped, Waiting, end_of, refused, resume, start};

/// 端 `handle` を引く。引けなければそのエラーで FALSE の一手を返して終える。
macro_rules! end {
    ($state:expr, $handle:expr, $other:expr) => {
        match end_of($state, $handle.0, $other)? {
            Ok(end) => end,
            Err(error) => return refused(error),
        }
    };
}

/// `start` で始め、[`resume`] で続く関数。
macro_rules! blocking {
    ($(#[$doc:meta])+ $name:ident($args:ty) = $begin:ident) => {
        $(#[$doc])+
        pub struct $name<N>(PhantomData<N>);

        impl<N: PartialEq + Clone + 'static> Operation for $name<N> {
            type Args = $args;
            type State<'a> = &'a mut dyn Calls<Name = N>;
            type Ask = Wait;
            type Next = Waiting;

            fn start(state: Self::State<'_>, args: Self::Args) -> Stepped {
                $begin(state, args)
            }

            fn resume(state: Self::State<'_>, next: Self::Next, woken: Woken) -> Stepped {
                resume(state, next, woken)
            }
        }
    };
}

blocking!(
    /// `ConnectNamedPipe(端, OVERLAPPED)`。
    ConnectNamedPipe((Handle, Va)) = connect
);
blocking!(
    /// `DisconnectNamedPipe(端)`。
    DisconnectNamedPipe((Handle,)) = disconnect
);
blocking!(
    /// `PeekNamedPipe(端, バッファ, 大きさ, 見たバイト数, 読める数, 残りの数)`。
    PeekNamedPipe((Handle, Va, DataLength, Va, Va, Va)) = peek
);
blocking!(
    /// `GetNamedPipeInfo(端, 作り, 書く側の大きさ, 読む側の大きさ, 作れる数)`。
    GetNamedPipeInfo((Handle, Flags, Va, Va, Va)) = info
);
blocking!(
    /// `GetNamedPipeHandleStateA` と W (利用者の名前の文字だけが違う)。
    GetNamedPipeHandleState((Handle, Va, Va, Va, Va, Va, DataLength)) = handle_state
);
blocking!(
    /// `SetNamedPipeHandleState(端, 読み方と待ち方, 集める数, 集める時間)`。
    SetNamedPipeHandleState((Handle, Va, Va, Va)) = set_state
);
blocking!(
    /// `TransactNamedPipe(端, 送るもの, その長さ, 受け取る所, その長さ, 転送量, OVERLAPPED)`。
    TransactNamedPipe((Handle, Va, DataLength, Va, DataLength, Va, Va)) = transact
);

/// つなぎと往復の OVERLAPPED (0 は無し) を読んで要求を始める。
fn overlapping<S: Calls + ?Sized>(state: &mut S, overlapped: Va) -> Result<Result<Option<Notice>, WinError>, Halt> {
    if overlapped.get() == 0 {
        return Ok(Ok(None));
    }
    let area = notice::begun(state, overlapped.get())?;
    notice::placed(state, Some(area), false)
}

fn connect<N>(state: &mut dyn Calls<Name = N>, (handle, overlapped): (Handle, Va)) -> Stepped
where
    N: PartialEq + Clone,
{
    let end = end!(state, handle, WinError::INVALID_FUNCTION);
    match overlapping(state, overlapped)? {
        Ok(notice) => start(state, end, Work::Connect, Outs::Nothing, notice),
        Err(error) => refused(error),
    }
}

fn disconnect<N: PartialEq + Clone>(state: &mut dyn Calls<Name = N>, (handle,): (Handle,)) -> Stepped {
    let end = end!(state, handle, WinError::INVALID_FUNCTION);
    start(state, end, Work::Disconnect, Outs::Nothing, None)
}

fn peek<N: PartialEq + Clone>(state: &mut dyn Calls<Name = N>, (handle, buffer, len, count, available, left): (Handle, Va, DataLength, Va, Va, Va)) -> Stepped {
    let end = end!(state, handle, WinError::INVALID_FUNCTION);
    if !state.pipes().rights(end).map_err(Halt::Broken)?.has(Rights::READ) {
        return refused(WinError::ACCESS_DENIED);
    }
    let size = usize::clamped(len.0);
    start(state, end, Work::Peek(size), Outs::Peek([buffer.get(), count.get(), available.get(), left.get()]), None)
}

/// 端のハンドル `handle` に問い合わせる。
fn look<N: PartialEq + Clone>(state: &mut dyn Calls<Name = N>, handle: Handle, at: impl FnOnce(EndKey) -> Asked) -> Stepped {
    let end = end!(state, handle, WinError::INVALID_PARAMETER);
    if !state.pipes().rights(end).map_err(Halt::Broken)?.has(Rights::READ_ATTRIBUTES) {
        return refused(WinError::ACCESS_DENIED);
    }
    start(state, end, Work::Look, Outs::Asked { end, at: at(end) }, None)
}

fn info<N: PartialEq + Clone>(state: &mut dyn Calls<Name = N>, (handle, flags, out, input, most): (Handle, Flags, Va, Va, Va)) -> Stepped {
    look(state, handle, |_| Asked::Info([flags.0, out.get(), input.get(), most.get()]))
}

fn handle_state<N: PartialEq + Clone>(state: &mut dyn Calls<Name = N>, (handle, mode, instances, collect, timeout, user, _size): (Handle, Va, Va, Va, Va, Va, DataLength)) -> Stepped {
    if user.get() != 0 {
        return Err(Halt::Refused(Kernel32Case::PipeUserName.into()));
    }
    if collect.get() != 0 || timeout.get() != 0 {
        return collected(state, handle, Rights::READ_ATTRIBUTES);
    }
    look(state, handle, |_| Asked::State([mode.get(), instances.get()]))
}

/// 同じ計算機の端に、集める数か時間を求めた答え。権利の無い端とつながりの無い端は、断る順を測っていないので扱わない。
fn collected<N: PartialEq + Clone>(state: &mut dyn Calls<Name = N>, handle: Handle, rights: Rights) -> Stepped {
    let end = end!(state, handle, WinError::INVALID_PARAMETER);
    let pipes = state.pipes();
    if pipes.rights(end).map_err(Halt::Broken)?.has(rights) && pipes.joined(end).is_some() {
        refused(WinError::INVALID_PARAMETER)
    } else {
        Err(Halt::Refused(Kernel32Case::CollectOnLimitedPipe.into()))
    }
}

fn set_state<N: PartialEq + Clone>(state: &mut dyn Calls<Name = N>, (handle, mode, collect, timeout): (Handle, Va, Va, Va)) -> Stepped {
    if collect.get() != 0 || timeout.get() != 0 {
        if mode.get() != 0 {
            return Err(Halt::Refused(Kernel32Case::CollectOnLimitedPipe.into()));
        }
        return collected(state, handle, Rights::WRITE_ATTRIBUTES);
    }
    if mode.get() == 0 {
        return Ok(Step::Done(Answer::new(TRUE)));
    }
    let mut word = [0; 4];
    Sheet::read(state, mode, &mut word)?;
    let Some(mode) = mode_of(u32::from_le_bytes(word)) else { return refused(WinError::INVALID_PARAMETER) };
    let other = if matches!(state.object(handle.0), Some(Object::Null)) { WinError::INVALID_FUNCTION } else { WinError::INVALID_PARAMETER };
    let end = end!(state, handle, other);
    let pipes = state.pipes();
    if !pipes.rights(end).map_err(Halt::Broken)?.has(Rights::WRITE_ATTRIBUTES) {
        return refused(WinError::ACCESS_DENIED);
    }
    if mode.message && pipes.joined(end).is_some_and(|(_, _, pipe)| !pipe.family.message) {
        return refused(WinError::INVALID_PARAMETER);
    }
    start(state, end, Work::Reshape(mode), Outs::Nothing, None)
}

fn transact<N: PartialEq + Clone>(state: &mut dyn Calls<Name = N>, (handle, send, send_len, buffer, len, count, overlapped): (Handle, Va, DataLength, Va, DataLength, Va, Va)) -> Stepped {
    let end = end!(state, handle, WinError::INVALID_FUNCTION);
    if !state.pipes().rights(end).map_err(Halt::Broken)?.has(Rights::READ.with(Rights::WRITE)) {
        return refused(WinError::ACCESS_DENIED);
    }
    let size = usize::clamped(len.0);
    match state.writable(buffer, size) {
        Ok(()) => {}
        Err(Halt::Fault(fault)) => return refused(WinError::of_buffer(fault, Touch::Out)),
        Err(halt @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Broken(_))) => return Err(halt),
    }
    let bytes = match state.bytes(send, usize::clamped(send_len.0)) {
        Ok(bytes) => bytes,
        Err(Halt::Fault(fault)) => return refused(WinError::of_buffer(fault, Touch::In)),
        Err(halt @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Broken(_))) => return Err(halt),
    };
    match overlapping(state, overlapped)? {
        Ok(notice) => start(state, end, Work::Trade(bytes, size), Outs::Read { buffer, count }, notice),
        Err(error) => refused(error),
    }
}

/// `GetNamedPipeServerProcessId(端, 番号)`。
///
/// # Errors
///
/// [`opener_id`] の拒むもの。
///
/// # 契約
/// - 後: サーバーの端を作ったプロセスの番号 @test(a_pipe_names_its_openers)
pub fn get_named_pipe_server_process_id<N: PartialEq + Clone>(state: &mut dyn Calls<Name = N>, (handle, out): (Handle, Va)) -> Result<Answer, Halt> {
    opener_id(state, handle, out, Side::Server)
}

/// `GetNamedPipeClientProcessId(端, 番号)`。
///
/// # Errors
///
/// [`opener_id`] の拒むもの。
///
/// # 契約
/// - 後: クライアントの端をつないだプロセスの番号 @test(a_pipe_names_its_openers)
pub fn get_named_pipe_client_process_id<N: PartialEq + Clone>(state: &mut dyn Calls<Name = N>, (handle, out): (Handle, Va)) -> Result<Answer, Halt> {
    opener_id(state, handle, out, Side::Client)
}

/// 端 `handle` のつながりの `side` の側を開いたプロセスの番号を `out` へ書く。
///
/// コンソール・ソケット・レジストリのキーのハンドル、番号を覚えていないつながり、サーバーの番号でない問い合わせの NULL の
/// 出力先とパイプの端でないハンドルの NULL の出力先は扱わない。サーバーの番号の NULL の出力先は ERROR_INSUFFICIENT_BUFFER。
fn opener_id<N: PartialEq + Clone>(state: &mut dyn Calls<Name = N>, handle: Handle, out: Va, side: Side) -> Result<Answer, Halt> {
    let found = end_of(state, handle.0, WinError::INVALID_FUNCTION)?;
    if out.get() == 0 {
        return match (found, side) {
            (Ok(_), Side::Server) => Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, FALSE)),
            (Ok(_), Side::Client) | (Err(_), _) => Err(Halt::Refused(Kernel32Case::NullProcessIdOut.into())),
        };
    }
    let end = match found {
        Ok(end) => end,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    match state.pipes().opener(end, side) {
        Some(Ok(id)) => {
            Sheet::write(state, out, &id.to_le_bytes())?;
            Ok(Answer::new(TRUE))
        }
        Some(Err(error)) => Ok(Answer::fail(error, FALSE)),
        None => Err(Halt::Refused(Kernel32Case::UnknownPipeOpener.into())),
    }
}
