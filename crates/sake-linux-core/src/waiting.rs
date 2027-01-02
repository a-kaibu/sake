//! `waitid(2)` の引数と、書く `siginfo` の欄。

use crate::pidns::{Named, View};
use crate::errno::Errno;
use crate::groups::Wanted;

/// 待たない (WNOHANG)。
const NO_HANG: u32 = 1;
/// 止まった子を知らせる (WSTOPPED)。
const STOPPED: u32 = 2;
/// 終わった子を知らせる (WEXITED)。
const EXITED: u32 = 4;
/// 続いた子を知らせる (WCONTINUED)。
const CONTINUED: u32 = 8;
/// 受け取らずに知らせる (WNOWAIT)。
const KEPT: u32 = 0x100_0000;
/// 呼んだスレッドの子だけ (__WNOTHREAD)。
const OWN_THREAD: u32 = 0x2000_0000;
/// 全ての子 (__WALL)。
const ALL: u32 = 0x4000_0000;
/// SIGCHLD でない子だけ (__WCLONE)。
const CLONED: u32 = 0x8000_0000;
/// SIGCHLD の番号。
const CHILD_SIGNAL: u32 = 17;

/// `waitid` の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanting {
    /// 待つ子。
    pub child: Wanted,
    /// 終わった子が無ければ、待たない。
    pub at_once: bool,
    /// 終わった子を知らせる。
    pub exited: bool,
    /// 止まった子を知らせる。
    pub stops: bool,
    /// 続いた子を知らせる。
    pub continues: bool,
    /// 知らせた子を残す。
    pub kept: bool,
    /// SIGCHLD でない子だけを待つ。
    pub cloned_only: bool,
}

/// waitid(2) の頼みの引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 番号の種類 (P_ALL など)。
    pub kind: u32,
    /// 番号。
    pub id: u32,
    /// 旗。
    pub options: u32,
}

/// 種類と番号が指す子と、旗の頼み。
///
/// # 契約
/// - 拒む: 知らない旗か種類、知らせる状態の無い旗、その種類に無い番号は EINVAL。`P_PIDFD` の番号が pidfd でなければ (`held` が無ければ) EBADF
/// - 後: 指す子と旗の頼み @test(sake-linux-core waiting::tests::kinds_name_children)
pub fn wanting(Asked { kind, id, options }: Asked, held: Option<u32>, view: View<'_>) -> Result<Wanting, Errno> {
    let known = NO_HANG | STOPPED | EXITED | CONTINUED | KEPT | OWN_THREAD | ALL | CLONED;
    if options & !known != 0 || options & (STOPPED | EXITED | CONTINUED) == 0 {
        return Err(Errno::Invalid);
    }
    let negative = id.cast_signed() < 0;
    let child = match kind {
        0 => Wanted::Any,
        1 if !negative && id != 0 => Wanted::Child(view.global(Named::new(id)).ok_or(Errno::NoChild)?),
        2 if id == 0 => Wanted::OwnGroup,
        2 if !negative => Wanted::Group(view.global(Named::new(id)).ok_or(Errno::NoChild)?),
        3 if !negative => match held {
            Some(process) => Wanted::Child(process),
            None => return Err(Errno::BadDescriptor),
        },
        _ => return Err(Errno::Invalid),
    };
    Ok(Wanting { child, at_once: options & NO_HANG != 0, exited: options & EXITED != 0, stops: options & STOPPED != 0, continues: options & CONTINUED != 0, kept: options & KEPT != 0, cloned_only: options & CLONED != 0 && options & ALL == 0 })
}

/// 知らせる子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    /// 終わり方の種類 (`si_code`)。
    pub code: u32,
    /// 子の番号。
    pub process: u32,
    /// 子の使う人。
    pub user: u32,
    /// 終了コードかシグナルの番号。
    pub status: u32,
}

/// `siginfo` に書く欄の位置と値。`wide` は 64 ビットのゲスト (欄の組が 8 バイトに揃う)。知らせる子が無ければ全て 0。
///
/// # 契約
/// - 後: `si_signo`・`si_errno`・`si_code`・`si_pid`・`si_uid`・`si_status` @test(sake-linux-core waiting::tests::the_fields_follow_the_width)
#[must_use]
pub const fn information(wide: bool, found: Option<Found>) -> [(u64, u32); 6] {
    let (signal, Found { code, process, user, status }) = match found {
        Some(found) => (CHILD_SIGNAL, found),
        None => (0, Found { code: 0, process: 0, user: 0, status: 0 }),
    };
    let [pid_at, uid_at, status_at] = if wide { [16, 20, 24] } else { [12, 16, 20] };
    [(0, signal), (4, 0), (8, code), (pid_at, process), (uid_at, user), (status_at, status)]
}

#[cfg(test)]
mod tests;
