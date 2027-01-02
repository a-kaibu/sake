//! `clone(2)` と `clone3(2)` の旗と引数の判断。作れるのは、SIGCHLD で終わるプロセスと、スレッド。

use crate::errno::Errno;

/// 終了のシグナルの欄 (CSIGNAL)。
const EXIT_SIGNAL: u64 = 0xFF;
/// SIGCHLD の番号。
const CHILD_SIGNAL: u64 = 17;
/// シグナルの番号の上限。
const SIGNALS: u64 = 64;
/// 親のメモリを使う旗 (CLONE_VM)。
const SAME_MEMORY: u64 = 0x100;
/// 作業の場所と umask を分け合う旗 (CLONE_FS)。
const SAME_PLACE: u64 = 0x200;
/// 記述子の表を分け合う旗 (CLONE_FILES)。
const SAME_FILES: u64 = 0x400;
/// シグナルの動作を分け合う旗 (CLONE_SIGHAND)。
const SAME_HANDLERS: u64 = 0x800;
/// 子が `execve` するか終わるまで親を止める旗 (CLONE_VFORK)。
const PARENT_WAITS: u64 = 0x4000;
/// 追う側が追うようにする旗 (CLONE_PTRACE)。
const TRACED: u64 = 0x2000;
/// 追う側に知らせない旗 (CLONE_UNTRACED)。
const UNTRACED: u64 = 0x80_0000;
/// 呼んだプロセスと同じ親にする旗 (CLONE_PARENT)。
const SAME_PARENT: u64 = 0x8000;
/// スレッドを作る旗 (CLONE_THREAD)。
const THREAD: u64 = 0x1_0000;
/// System V のセマフォの取り消しの並びを分け合う旗 (CLONE_SYSVSEM)。取り消しの並びはプロセスが持つので、スレッドはこれを分け合うものだけを作る。
const SAME_UNDO: u64 = 0x4_0000;
/// 子のスレッドの局所の場所を置く旗 (CLONE_SETTLS)。
const SET_TLS: u64 = 0x8_0000;
/// 子の番号を親へ書く旗。
const PARENT_SETTID: u64 = 0x10_0000;
/// 子がメモリを手放すときに番号を 0 にする旗。
const CHILD_CLEARTID: u64 = 0x20_0000;
/// 昔の旗 (CLONE_DETACHED)。`clone3` は受けない。
const DETACHED: u64 = 0x40_0000;
/// 子の番号を子へ書く旗。
const CHILD_SETTID: u64 = 0x100_0000;
/// 子の関数へ配る動作を既定に戻す旗 (CLONE_CLEAR_SIGHAND)。
const CLEAR_HANDLERS: u64 = 0x1_0000_0000;
/// 子を新しい繋いだ所の名前空間に入れる旗 (CLONE_NEWNS)。
const NEW_MOUNT: u64 = 0x0002_0000;
/// 子を新しい利用者の名前空間に入れる旗 (CLONE_NEWUSER)。
const NEW_USER: u64 = 0x1000_0000;
/// 子を新しい機械の名前の名前空間に入れる旗 (CLONE_NEWUTS)。
const NEW_UTS: u64 = 0x0400_0000;
/// 子を新しい IPC の名前空間に入れる旗 (CLONE_NEWIPC)。
const NEW_IPC: u64 = 0x0800_0000;
/// 子を cgroup に入れる旗 (CLONE_INTO_CGROUP)。
const INTO_CGROUP: u64 = 0x2_0000_0000;
/// 後で作る子を新しい時刻の名前空間に入れる旗 (CLONE_NEWTIME)。`clone` では終了のシグナルの欄と重なるので、`clone3` だけが受ける。
const NEW_TIME: u64 = 0x80;
/// 子を新しい cgroup の名前空間に入れる旗 (CLONE_NEWCGROUP)。
const NEW_CGROUP: u64 = 0x0200_0000;
/// 子を新しい PID の名前空間に入れる旗 (CLONE_NEWPID)。
const NEW_PID: u64 = 0x2000_0000;
/// `clone3` の知っている旗。
const KNOWN: u64 = 0xFFFF_FFFF | CLEAR_HANDLERS | INTO_CGROUP;
/// 作るプロセスで扱える旗。
const HANDLED: u64 = SAME_MEMORY | PARENT_WAITS | PARENT_SETTID | CHILD_CLEARTID | CHILD_SETTID | CLEAR_HANDLERS | TRACED | UNTRACED | NEW_MOUNT | NEW_USER | NEW_UTS | NEW_IPC | NEW_TIME | NEW_CGROUP | NEW_PID;
/// スレッドが分け合うもの。一つでも欠けるスレッドは扱わない使い方。
const THREAD_SHARES: u64 = SAME_MEMORY | SAME_PLACE | SAME_FILES | SAME_HANDLERS | THREAD | SAME_UNDO;
/// スレッドで扱える旗。`DETACHED` は `clone` では無視される。
const THREAD_HANDLED: u64 = THREAD_SHARES | SET_TLS | PARENT_SETTID | CHILD_CLEARTID | CHILD_SETTID | DETACHED | TRACED | UNTRACED | NEW_UTS | NEW_TIME | NEW_CGROUP;

/// `struct clone_args` の、最初の版のバイト数。
const FIRST_VERSION: u64 = 64;
/// `struct clone_args` の、cgroup の欄までのバイト数。
const CGROUP_VERSION: u64 = 88;
/// `struct clone_args` として読むバイト数の上限 (ページ一つ)。
const LARGEST: u64 = 4096;
/// `set_tid` の番号の数の上限。
const PID_LEVELS: u64 = 32;

/// 作るプロセスのメモリと、作る間の親。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sharing {
    /// 子はメモリの写しを持ち、親はそのまま続ける。
    Copy,
    /// 子はメモリの写しを持ち、親は子が `execve` するか終わるまで止まる (CLONE_VFORK)。
    CopyAndWait,
    /// 子は親のメモリを使い、親は子が `execve` するか終わるまで止まる (CLONE_VM と CLONE_VFORK)。
    Borrow,
}

/// 作るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 新しいプロセス。
    Process {
        /// 子のメモリと、親が待つか。
        sharing: Sharing,
        /// 子の関数へ配る動作を既定に戻すか。
        resets_handlers: bool,
    },
    /// 呼んだプロセスの新しいスレッド。
    Thread,
}

/// 子が入る新しい名前空間。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Entering {
    /// 利用者の名前空間。
    pub user: bool,
    /// 繋いだ所の名前空間。
    pub mount: bool,
    /// 機械の名前の名前空間。
    pub uts: bool,
    /// IPC の名前空間。
    pub ipc: bool,
    /// 時刻の名前空間。
    pub time: bool,
    /// cgroup の名前空間。
    pub cgroup: bool,
    /// PID の名前空間。
    pub pid: bool,
}

/// 旗の頼む作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cloning {
    /// 作るもの。
    pub kind: Kind,
    /// 子の番号を親へ書くか。
    pub tells_parent: bool,
    /// 子の番号を子へ書くか。
    pub tells_child: bool,
    /// 子がメモリを手放すときに番号を 0 にするか。
    pub clears: bool,
    /// 子のスレッドの局所の場所を置くか。
    pub sets_tls: bool,
    /// 子が入る新しい名前空間。
    pub entering: Entering,
    /// 追う側が追うように頼むか (CLONE_PTRACE)。
    pub asks_trace: bool,
    /// 追う側に知らせないか (CLONE_UNTRACED)。
    pub untraced: bool,
}

/// 作れない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Linux も断る。
    Errno(Errno),
    /// 扱わない使い方。
    Unsupported,
}

/// 旗 `flags` (終了のシグナルを除く) と、終了のシグナル `exit_signal` の頼む作り方。
///
/// # 契約
/// - 拒む: Linux の断る組は EINVAL。プロセスでは SIGCHLD でない終了のシグナル、親を止めないメモリの分け合い、他の旗、スレッドでは分け合わないものと他の旗は扱わない使い方
/// - 後: 旗の頼む作り方。スレッドの終了のシグナルは見ない @test(sake-linux-core clone::tests::flags_choose_the_shape) @test(sake-linux-core clone::tests::threads_share_everything)
const fn shape(flags: u64, exit_signal: u64) -> Result<Cloning, Refused> {
    if (flags & THREAD != 0 && flags & SAME_HANDLERS == 0) || (flags & SAME_HANDLERS != 0 && flags & SAME_MEMORY == 0) || (flags & NEW_USER != 0 && flags & (THREAD | SAME_PLACE) != 0) || (flags & NEW_IPC != 0 && flags & SAME_UNDO != 0) || (flags & NEW_PID != 0 && flags & THREAD != 0) || (flags & NEW_MOUNT != 0 && flags & SAME_PLACE != 0) {
        return Err(Refused::Errno(Errno::Invalid));
    }
    let kind = if flags & THREAD != 0 {
        if flags & THREAD_SHARES != THREAD_SHARES || flags & !THREAD_HANDLED != 0 {
            return Err(Refused::Unsupported);
        }
        Kind::Thread
    } else {
        if exit_signal != CHILD_SIGNAL || flags & !HANDLED != 0 {
            return Err(Refused::Unsupported);
        }
        let sharing = match (flags & SAME_MEMORY != 0, flags & PARENT_WAITS != 0) {
            (false, false) => Sharing::Copy,
            (false, true) => Sharing::CopyAndWait,
            (true, true) => Sharing::Borrow,
            (true, false) => return Err(Refused::Unsupported),
        };
        Kind::Process { sharing, resets_handlers: flags & CLEAR_HANDLERS != 0 }
    };
    Ok(Cloning {
        kind,
        tells_parent: flags & PARENT_SETTID != 0,
        tells_child: flags & CHILD_SETTID != 0,
        clears: flags & CHILD_CLEARTID != 0,
        sets_tls: flags & SET_TLS != 0,
        entering: Entering { user: flags & NEW_USER != 0, mount: flags & NEW_MOUNT != 0, uts: flags & NEW_UTS != 0, ipc: flags & NEW_IPC != 0, time: flags & NEW_TIME != 0, cgroup: flags & NEW_CGROUP != 0, pid: flags & NEW_PID != 0 },
        asks_trace: flags & TRACED != 0,
        untraced: flags & UNTRACED != 0,
    })
}

/// `clone(2)` の旗の欄 (下の 8 ビットが終了のシグナル) の頼む作り方。
///
/// # 契約
/// - 拒む: Linux の断る組は EINVAL、扱わない旗は扱わない使い方
/// - 後: 旗の頼む作り方 @test(sake-linux-core clone::tests::flags_choose_the_shape)
pub fn combined(flags: u32) -> Result<Cloning, Refused> {
    let flags = u64::from(flags);
    shape(flags & !EXIT_SIGNAL, flags & EXIT_SIGNAL)
}

/// `clone3` に渡された長さ `size` の、読むバイト数。
///
/// # 契約
/// - 拒む: ページより長ければ E2BIG、最初の版より短ければ EINVAL
/// - 後: `size` @test(sake-linux-core clone::tests::sizes_are_bounded)
pub fn readable(size: u64) -> Result<usize, Errno> {
    if size > LARGEST {
        Err(Errno::ArgumentsTooLong)
    } else if size < FIRST_VERSION {
        Err(Errno::Invalid)
    } else {
        usize::try_from(size).map_err(|_| Errno::Invalid)
    }
}

/// `clone3` の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arguments {
    /// 作り方。
    pub cloning: Cloning,
    /// 子の番号を親へ書く番地。
    pub parent_id_at: u64,
    /// 子の番号を子へ書く番地。
    pub child_id_at: u64,
    /// 子のスタックポインタ。0 なら親と同じ。
    pub stack: u64,
    /// 子のスレッドの局所の場所 (`tls`)。
    pub tls: u64,
}

/// `text` の `index` 番目の 64 ビットの欄。欄が無ければ 0 (短い版の欄は 0)。
fn word(text: &[u8], index: usize) -> u64 {
    let (words, _) = text.as_chunks::<8>();
    match words.get(index) {
        Some(bytes) => u64::from_le_bytes(*bytes),
        None => 0,
    }
}

/// 読んだ `struct clone_args` の頼み。`privileged` はユーザー 0 か。
///
/// # 契約
/// - 前: 長さは [`readable`] の通り @caller
/// - 拒む: 知らない欄が 0 でなければ E2BIG、Linux の断る値は EINVAL、特権の無い `set_tid` は EPERM。`set_tid`・cgroup と [`shape`] の扱わない旗は扱わない使い方
/// - 後: 欄の頼み。スタックポインタはスタックの終わり @test(sake-linux-core clone::tests::the_fields_are_read)
pub fn arguments(text: &[u8], privileged: bool) -> Result<Arguments, Refused> {
    let invalid = Refused::Errno(Errno::Invalid);
    for (index, byte) in (0_u64..).zip(text) {
        if index >= CGROUP_VERSION && *byte != 0 {
            return Err(Refused::Errno(Errno::ArgumentsTooLong));
        }
    }
    let [flags, child_id_at, parent_id_at, exit_signal] = [word(text, 0), word(text, 2), word(text, 3), word(text, 4)];
    let [stack, stack_size, set_tid, set_tid_size] = [word(text, 5), word(text, 6), word(text, 8), word(text, 9)];
    let numbered = set_tid_size != 0;
    if set_tid_size > PID_LEVELS || (set_tid != 0) != numbered || exit_signal > SIGNALS {
        return Err(invalid);
    }
    let group = word(text, 10);
    if flags & INTO_CGROUP != 0 && (group > 0x7FFF_FFFF || u64::try_from(text.len()).is_ok_and(|len| len < CGROUP_VERSION)) {
        return Err(invalid);
    }
    let both_handlers = flags & CLEAR_HANDLERS != 0 && flags & SAME_HANDLERS != 0;
    let signalled_sibling = flags & (THREAD | SAME_PARENT) != 0 && exit_signal != 0;
    if flags & !KNOWN != 0 || flags & (DETACHED | (EXIT_SIGNAL & !NEW_TIME)) != 0 || both_handlers || signalled_sibling || (stack == 0) != (stack_size == 0) {
        return Err(invalid);
    }
    let cloning = shape(flags, exit_signal)?;
    if numbered {
        return Err(if privileged { Refused::Unsupported } else { Refused::Errno(Errno::NotPermitted) });
    }
    Ok(Arguments { cloning, parent_id_at, child_id_at, stack: stack.wrapping_add(stack_size), tls: word(text, 7) })
}

#[cfg(test)]
mod tests;
