//! 特権の要る呼び出し (`chroot`・`mount`・`reboot` など) の、特権の無い利用者への答え。
//!
//! Linux は呼び出しごとに、引数のどこまでを確かめてから権限を断るかが違う。順は普通の利用者で測った
//! (`guest/linux/process.c` の場面 `privileged`)。

use crate::errno::Errno;

/// 特権の要る呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Privileged {
    /// `chroot`。
    ChangeRoot,
    /// `mount`。
    Mount,
    /// 旗の無い `umount` (i386)。
    Unmount,
    /// `umount2`。
    UnmountWith,
    /// `pivot_root`。
    PivotRoot,
    /// `swapon`。
    SwapOn,
    /// `swapoff`。
    SwapOff,
    /// `reboot`。
    Reboot,
    /// `sethostname`。
    HostName,
    /// `setdomainname`。
    DomainName,
    /// `init_module`。
    InitModule,
    /// `delete_module`。
    DeleteModule,
    /// `unshare`。
    Unshare,
}

/// `umount2` の知っている旗 (`MNT_FORCE`・`MNT_DETACH`・`MNT_EXPIRE`・`UMOUNT_NOFOLLOW`)。
const UNMOUNT_FLAGS: u32 = 0xF;
/// `UMOUNT_NOFOLLOW`。
const NO_FOLLOW: u32 = 8;
/// `swapon` の知っている旗 (`SWAP_FLAG_PRIO_MASK`・`SWAP_FLAG_PREFER`・`SWAP_FLAG_DISCARD` とその二つの形)。
const SWAP_FLAGS: u32 = 0x7_FFFF;

/// `umount2` の旗を読み、最後の名前のリンクをたどるかを答える。
///
/// # 契約
/// - 拒む: 知らない旗があれば EINVAL
/// - 後: `UMOUNT_NOFOLLOW` が無ければ `true` @test(processes_behave_like_linux)
pub const fn unmount_follows(flags: u32) -> Result<bool, Errno> {
    if flags & !UNMOUNT_FLAGS != 0 { Err(Errno::Invalid) } else { Ok(flags & NO_FOLLOW == 0) }
}

/// `swapon` の旗を確かめる。
///
/// # 契約
/// - 拒む: 知らない旗があれば EINVAL
pub const fn swap_flags(flags: u32) -> Result<(), Errno> {
    if flags & !SWAP_FLAGS != 0 { Err(Errno::Invalid) } else { Ok(()) }
}

/// CLONE_NEWUSER。
const NEW_USER: u32 = 0x1000_0000;
/// `CLONE_NEWNS`。
const NEW_MOUNT: u32 = 0x0002_0000;
/// CLONE_NEWUTS。
const NEW_UTS: u32 = 0x0400_0000;
/// CLONE_NEWIPC。
const NEW_IPC: u32 = 0x0800_0000;
/// `unshare` の旗。後で作る子を新しい時刻の名前空間に入れる (CLONE_NEWTIME)。
const NEW_TIME: u32 = 0x80;
/// `unshare` の旗 (CLONE_NEWCGROUP)。
const NEW_CGROUP: u32 = 0x0200_0000;
/// `unshare` の旗。後で作る子を新しい PID の名前空間に入れる (CLONE_NEWPID)。
const NEW_PID: u32 = 0x2000_0000;
/// CLONE_SYSVSEM。
const SAME_UNDO: u32 = 0x4_0000;
/// 特権の要る名前空間 (時刻・mount・cgroup・UTS・IPC・PID・ネットワーク)。
const NAMESPACES: u32 = 0x80 | 0x0002_0000 | 0x0200_0000 | 0x0400_0000 | 0x0800_0000 | 0x2000_0000 | 0x4000_0000;
/// 名前空間でない、分け合いをやめる旗 (VM・FS・FILES・SIGHAND・THREAD・SYSVSEM)。
const SHARED: u32 = 0x100 | 0x200 | 0x400 | 0x800 | 0x1_0000 | 0x4_0000;

/// `unshare` の頼む新しい名前空間。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unsharing {
    /// 利用者の名前空間。
    pub user: bool,
    /// 繋いだ所の名前空間。
    pub mount: bool,
    /// 機械の名前の名前空間。
    pub uts: bool,
    /// IPC の名前空間。
    pub ipc: bool,
    /// 子の時刻の名前空間。
    pub time: bool,
    /// cgroup の名前空間。
    pub cgroup: bool,
    /// 子の PID の名前空間。
    pub pid: bool,
    /// 他の種類を頼んでいないか。
    pub alone: bool,
}

/// 特権の無い `unshare` の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unshared {
    /// 分け合っているものは無いので、何もせずに成功する。
    Done,
    /// 断る。
    Refused(Errno),
    /// 名前空間を作る。
    New(Unsharing),
}

/// 成功した `unshare` が、セマフォの操作の取り消しの並びを手放すか (他のスレッドと分け合っていなければ、その時に戻す)。
#[must_use]
pub const fn drops_undo(flags: u32) -> bool {
    flags & (SAME_UNDO | NEW_IPC) != 0
}

/// `unshare` の旗の頼むもの。権限は呼ぶ側が確かめる。
///
/// # 契約
/// - 後: 知らない旗は EINVAL、利用者と繋いだ所と機械の名前と IPC と時刻と cgroup と PID の他の名前空間の旗は利用者の名前空間を作らなければ EPERM、名前空間を作らなければ成功 @test(processes_behave_like_linux)
#[must_use]
pub const fn unshared(flags: u32) -> Unshared {
    if flags & !(NEW_USER | NAMESPACES | SHARED) != 0 {
        Unshared::Refused(Errno::Invalid)
    } else if flags & (NEW_USER | NEW_MOUNT | NEW_UTS | NEW_IPC | NEW_TIME | NEW_CGROUP | NEW_PID) != 0 {
        Unshared::New(Unsharing { user: flags & NEW_USER != 0, mount: flags & NEW_MOUNT != 0, uts: flags & NEW_UTS != 0, ipc: flags & NEW_IPC != 0, time: flags & NEW_TIME != 0, cgroup: flags & NEW_CGROUP != 0, pid: flags & NEW_PID != 0, alone: flags & NAMESPACES & !(NEW_MOUNT | NEW_UTS | NEW_IPC | NEW_TIME | NEW_CGROUP | NEW_PID) == 0 })
    } else if flags & NAMESPACES != 0 {
        Unshared::Refused(Errno::NotPermitted)
    } else {
        Unshared::Done
    }
}
