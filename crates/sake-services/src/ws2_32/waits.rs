//! 待つソケットの呼び出し (connect・accept・send・recv) の、止め方と続け方。
//!
//! 止まるスレッドは自分の鈴で待ち、表 ([`crate::sakenet`]) が変わるたびに起きて確かめ直す。Windows 実機
//! (guest/winwait.golden) で測った、待っている間にソケットを閉じたときの答えは、recv が WSAECONNABORTED、accept と UDP の recvfrom が
//! WSAEINTR、connect が WSAENOTSOCK。

use kome::{Deadline, Instant, Interruptible, ObjectId, SignalMode, SignalOp, SignalSpec, WaitMode, WaitOutcome, WaitStart};
use sake::end::{End, or_limit};
use sake::guest::Va;
use sake::win::api::{At, Dll, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::{Handle, SocketKey};
use sake::win::leaf::{Bell, Loans, Waits, enter};
use sake::win::{Env, Pending, Reply, Windows, state};
use sake_net_core::socket::Lookup;
use sake_net_core::winsock::stream::Filling;
use sake_save::Save;

use crate::ws2_32::Ws2_32;
use crate::ws2_32::cases::Ws2_32Case;
use crate::ws2_32::connected;
use crate::ws2_32::resolve;
use crate::ws2_32::selected::{self, Selection};
use crate::ws2_32::socket::{SOCKET_ERROR, held};
use sake_net_core::winsock::stream::Failure;

/// 続ける呼び出し。
#[derive(Clone, Debug, Save)]
pub(super) enum Call {
    /// `at` (ナノ秒) に理由 `failure` で失敗する接続。
    #[save(1)]
    Connect {
        #[save(1)]
        at: u64,
        #[save(2, absent = Failure::Refused)]
        failure: Failure,
    },
    /// 受け付け。
    #[save(2)]
    Accept {
        #[save(1)]
        name: Va,
        #[save(2)]
        length: Va,
    },
    /// 送り。
    #[save(3)]
    Send {
        #[save(1)]
        data: Va,
        #[save(2)]
        len: u32,
    },
    /// 受け。`keep` は MSG_PEEK。
    #[save(4)]
    Receive {
        #[save(1)]
        data: Va,
        #[save(2)]
        filling: Filling,
        #[save(3)]
        keep: bool,
    },
    /// 集合を見る (select)。[`Waiting`] のソケットは集合の初めのもの。
    #[save(5)]
    Select(#[save(1)] Selection),
    /// UDP の受け。`keep` は MSG_PEEK で、`name` が 0 でなければ送り手の番地を書く。
    #[save(6)]
    ReceiveFrom {
        #[save(1)]
        data: Va,
        #[save(2)]
        len: u32,
        #[save(3)]
        keep: bool,
        #[save(4)]
        name: Va,
        #[save(5)]
        name_length: Va,
    },
    /// 呼ぶ側の返事を待つ、外への接続。
    #[save(7)]
    Dialing,
}

/// 呼び出し一つ。
#[derive(Clone, Debug, Save)]
pub(super) struct Waiting {
    /// 呼び出したソケットの番号。
    #[save(1)]
    pub(super) socket: u32,
    #[save(2)]
    pub(super) key: SocketKey,
    #[save(3)]
    pub(super) call: Call,
}

/// 一度試した結果。
#[derive(Debug)]
pub(super) enum Step {
    /// 答えが出た。
    Done(Reply),
    /// 待つ。続きの形を持つ。
    Wait(Call),
}

/// 待ちの続き。
pub(super) const WAITS: Waits = Waits { woken, forget };

fn woken(loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), at: At, _: WaitOutcome) -> Result<Reply, End> {
    let mut ctx: Ctx<'_, '_, Ws2_32> = enter(loans, process, at)?;
    let thread = ctx.thread();
    let process = ctx.core().process;
    ctx.beside().dll_mut().blocked.remove(&(process, thread));
    if ctx.dll().looking.contains_key(&thread) { resolve::resumed(&mut ctx) } else { resumed(&mut ctx) }
}

fn forget(loans: &mut Loans<'_>, win: &mut Windows, thread: kome::ThreadId) -> Result<(), End> {
    let process = win.process();
    let (ws2, net, _) = <Ws2_32 as sake::win::ctx::DllState>::lend(loans, process).ok_or(state("ws2_32 の状態"))?;
    ws2.waiting.remove(&thread);
    if let Some(looking) = ws2.looking.remove(&thread) {
        net.machine.forget_lookup(looking.lookup);
    }
    net.blocked.remove(&(process, thread));
    Ok(())
}

/// 止まっていた呼び出しを続ける。
fn resumed(ctx: &mut Ctx<'_, '_, Ws2_32>) -> Result<Reply, End> {
    let thread = ctx.thread();
    let waiting = ctx.dll_mut().waiting.remove(&thread).ok_or(state("止まった呼び出しの覚えが無い"))?;
    let handle = Handle(waiting.socket);
    let open = matches!(ctx.dll().sockets.lookup(handle, held(ctx, handle)), Lookup::Open(key) if key == waiting.key);
    // select は閉じたソケットを自分で数える。
    if !open && !matches!(waiting.call, Call::Select(_)) {
        let error = match waiting.call {
            Call::Connect { .. } | Call::Dialing => WinError::WSA_NOT_SOCKET,
            Call::Accept { .. } | Call::ReceiveFrom { .. } => WinError::WSA_INTERRUPTED,
            Call::Receive { .. } => WinError::WSA_CONNECTION_ABORTED,
            Call::Select(_) => return Err(state("select は閉じたソケットを自分で数える")),
            Call::Send { .. } => return Err(unsupported("send", Ws2_32Case::SocketHandleClosed)),
        };
        return ctx.fail(error, SOCKET_ERROR);
    }
    run(ctx, waiting)
}

/// 呼び出し `waiting` を試し、待つなら呼んだスレッドを止める。
pub(super) fn run(ctx: &mut Ctx<'_, '_, Ws2_32>, waiting: Waiting) -> Result<Reply, End> {
    let call = match connected::attempt(ctx, waiting.clone())? {
        Step::Done(reply) => return Ok(reply),
        Step::Wait(call) => call,
    };
    let deadline = match call {
        Call::Connect { at, .. } => Deadline::At(Instant::from_nanos(at)),
        Call::Select(ref selection) => selected::wakes_at(ctx, selection)?,
        Call::Accept { .. } | Call::Send { .. } | Call::Receive { .. } | Call::ReceiveFrom { .. } | Call::Dialing => Deadline::Never,
    };
    let thread = ctx.thread();
    let process = ctx.core().process;
    let bell = bell(ctx)?;
    match or_limit(ctx.env().kernel.wait(thread, &[bell], WaitMode::Any, deadline, Interruptible::No))? {
        Ok(WaitStart::Blocked) => {
            ctx.dll_mut().waiting.insert(thread, Waiting { call, ..waiting });
            ctx.beside().dll_mut().blocked.insert((process, thread), bell);
            Ok(Reply::Block(Pending::Leaf(Dll::Ws2_32)))
        }
        // 鈴は前の呼び出しの知らせが残っていた。
        Ok(WaitStart::Done(_)) => run(ctx, Waiting { call, ..waiting }),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// 呼んだスレッドの鈴。無ければ作る。
pub(super) fn bell(ctx: &mut Ctx<'_, '_, Ws2_32>) -> Result<ObjectId, End> {
    let thread = ctx.thread();
    if let Some(&bell) = ctx.dll().bells.get(&thread) {
        return Ok(bell);
    }
    let process = ctx.core().process;
    let bell = or_limit(ctx.env().kernel.create_object(process, SignalSpec::new(SignalMode::Consume, 1)))?.map_err(End::Limit)?;
    ctx.dll_mut().bells.insert(thread, bell);
    Ok(bell)
}

/// 鈴 `bells` を鳴らす。
pub(super) fn ring(ctx: &mut Ctx<'_, '_, Ws2_32>, bells: &[Bell]) -> Result<(), End> {
    for bell in bells {
        ctx.env().kernel.signal(bell.process, bell.object, SignalOp::Set(1))?;
    }
    Ok(())
}

/// 表が変わったので、止まっているスレッドを全て起こす。
pub(super) fn changed(ctx: &mut Ctx<'_, '_, Ws2_32>) -> Result<(), End> {
    let bells = ctx.beside().dll().bells();
    ring(ctx, &bells)
}
