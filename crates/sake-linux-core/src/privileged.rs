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
/// 特権の要る名前空間 (時刻・mount・cgroup・UTS・IPC・PID・ネットワーク)。
const NAMESPACES: u32 = 0x80 | 0x0002_0000 | 0x0200_0000 | 0x0400_0000 | 0x0800_0000 | 0x2000_0000 | 0x4000_0000;
/// 名前空間でない、分け合いをやめる旗 (VM・FS・FILES・SIGHAND・THREAD・SYSVSEM)。
const SHARED: u32 = 0x100 | 0x200 | 0x400 | 0x800 | 0x1_0000 | 0x4_0000;

/// 特権の無い `unshare` の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unshared {
    /// 分け合っているものは無いので、何もせずに成功する。
    Done,
    /// 断る。
    Refused(Errno),
    /// 利用者の名前空間を作る (識別と権限が変わる)。`alone` は、他の種類の名前空間を頼んでいないか。
    UserNamespace {
        /// 他の種類を頼んでいないか。
        alone: bool,
    },
}

/// 一つのスレッドだけのプロセスが、特権なしに `unshare` した結果。
///
/// # 契約
/// - 後: 知らない旗は EINVAL、利用者の名前空間を作らない名前空間の旗は EPERM、他は成功 @test(processes_behave_like_linux)
#[must_use]
pub const fn unshared(flags: u32) -> Unshared {
    if flags & !(NEW_USER | NAMESPACES | SHARED) != 0 {
        Unshared::Refused(Errno::Invalid)
    } else if flags & NEW_USER != 0 {
        Unshared::UserNamespace { alone: flags & NAMESPACES == 0 }
    } else if flags & NAMESPACES != 0 {
        Unshared::Refused(Errno::NotPermitted)
    } else {
        Unshared::Done
    }
}
