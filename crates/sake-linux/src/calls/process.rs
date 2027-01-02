//! プロセスを作り、待ち、合図を送る呼び出しの引数。

use sake_linux_core::clone::Entering;
use sake_linux_core::groups::Recipient;
use sake_linux_core::pidns::{Named, View};
use super::*;

/// kill(2)。
///
/// # 契約
/// - 後: 宛先は `target` (0 と負はプロセスグループ) @test(signals::signals_are_sent_like_linux) @test(groups_behave_like_linux)
pub(super) fn kill(view: View<'_>, target: u32, signal: u32) -> Result<Outcome, Failure> {
    let to = Recipient::numbered(target).seen(view).ok_or(Errno::NoProcess)?;
    Ok(Outcome::Send(Sending { to, group: None, signal, directed: false }))
}

/// tkill(2) と tgkill(2)。`group` は tgkill のスレッドの組。
///
/// # 契約
/// - 拒む: 0 以下の番号は EINVAL
/// - 後: 宛先のスレッドは `target` @test(signals::signals_are_sent_like_linux)
pub(super) fn thread_kill(view: View<'_>, group: Option<u32>, target: u32, signal: u32) -> Result<Outcome, Failure> {
    if target.cast_signed() <= 0 || group.is_some_and(|group| group.cast_signed() <= 0) {
        return Err(Errno::Invalid.into());
    }
    let global = |number| view.global(Named::new(number)).ok_or(Errno::NoProcess);
    Ok(Outcome::Send(Sending { to: Recipient::Process(global(target)?), group: group.map(global).transpose()?, signal, directed: true }))
}

/// 作るプロセスかスレッドの頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spawn {
    /// 作るもの。
    pub kind: Kind,
    /// 子がメモリを手放すときに、他に使うプロセスが残っていれば 0 を書く番地。0 なら書かない。
    pub cleared_at: u64,
    /// 子のスタックポインタ。0 なら親と同じ。
    pub stack: u64,
    /// 子の番号を親のメモリへ書く番地。
    pub parent_id_at: Option<u64>,
    /// 子の番号を子のメモリへ書く番地。
    pub child_id_at: Option<u64>,
    /// 子のスレッドの局所の場所にする値 (`tls` の引数)。
    pub thread_local: Option<u64>,
    /// 子が入る新しい名前空間。
    pub entering: Entering,
    /// CLONE_PTRACE。
    pub asks_trace: bool,
    /// CLONE_UNTRACED。
    pub untraced: bool,
}

impl Spawn {
    /// `fork` と `vfork` の頼み。
    pub(super) const fn forking(sharing: Sharing) -> Spawn {
        let kind = Kind::Process { sharing, resets_handlers: false };
        Spawn { kind, cleared_at: 0, stack: 0, parent_id_at: None, child_id_at: None, thread_local: None, entering: Entering { user: false, mount: false, uts: false, ipc: false, time: false, cgroup: false, pid: false }, asks_trace: false, untraced: false }
    }
}

/// 旗の頼む作り方と番地から、作るプロセスの頼み。
///
/// # 契約
/// - 後: 旗の頼まない番地は書かない @test(processes_behave_like_linux)
pub(super) const fn spawned(cloning: Cloning, stack: u64, parent_id_at: u64, child_id_at: u64, tls: u64) -> Spawn {
    let cleared_at = if cloning.clears { child_id_at } else { 0 };
    let parent_id_at = if cloning.tells_parent { Some(parent_id_at) } else { None };
    let child_id_at = if cloning.tells_child { Some(child_id_at) } else { None };
    let thread_local = if cloning.sets_tls { Some(tls) } else { None };
    Spawn { kind: cloning.kind, cleared_at, stack, parent_id_at, child_id_at, thread_local, entering: cloning.entering, asks_trace: cloning.asks_trace, untraced: cloning.untraced }
}

/// 作れない理由の、呼び出しの失敗。
pub(super) const fn unmade(refused: Refused) -> Failure {
    match refused {
        Refused::Errno(errno) => Failure::Errno(errno),
        Refused::Unsupported => Failure::Unsupported(Case::Clone),
    }
}

/// 待たない (WNOHANG)。
pub(super) const NO_HANG: u32 = 1;

/// 止まった子を知らせる (WUNTRACED)。
pub(super) const UNTRACED: u32 = 2;

/// 続いた子を知らせる (WCONTINUED)。
pub(super) const CONTINUED: u32 = 8;

/// wait4 の受ける旗: WNOHANG・WUNTRACED・WCONTINUED・__WNOTHREAD・__WALL・__WCLONE。
pub(super) const WAIT_FLAGS: u32 = 1 | 2 | 8 | 0x2000_0000 | 0x4000_0000 | 0x8000_0000;

/// SIGCHLD でない子だけを待つ (__WCLONE)。
pub(super) const CLONED: u32 = 0x8000_0000;

/// SIGCHLD の子も待つ (__WALL)。
pub(super) const ALL: u32 = 0x4000_0000;

/// wait4(2) と waitpid(2)。
///
/// # 契約
/// - 拒む: 知らない旗なら EINVAL、符号を反せないグループの番号なら ESRCH、呼んだ側の名前空間に無い番号なら ECHILD
/// - 後: 番号と旗の頼み @test(processes_behave_like_linux)
pub(super) fn await_child(view: View<'_>, who: u32, status_at: u64, options: u32, usage_at: u64) -> Result<Await, Failure> {
    if options & !WAIT_FLAGS != 0 {
        return Err(Failure::Errno(Errno::Invalid));
    }
    let child = Wanted::numbered(who)?.seen(view).ok_or(Errno::NoChild)?;
    Ok(Await { child, status_at, usage_at, at_once: options & NO_HANG != 0, would_block: false, stops: options & UNTRACED != 0, continues: options & CONTINUED != 0, cloned_only: options & CLONED != 0 && options & ALL == 0, information: None })
}
