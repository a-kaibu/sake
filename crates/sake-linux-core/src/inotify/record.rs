//! 呼び出しの引数の旗。

use crate::errno::Errno;

/// `IN_ALL_EVENTS`。
const ALL_EVENTS: u32 = 0xFFF;
pub(super) const ONLY_DIRECTORY: u32 = 0x0100_0000;
pub(super) const DONT_FOLLOW: u32 = 0x0200_0000;
pub(super) const EXCL_UNLINK: u32 = 0x0400_0000;
pub(super) const MASK_CREATE: u32 = 0x1000_0000;
pub(super) const MASK_ADD: u32 = 0x2000_0000;
pub(super) const ONESHOT: u32 = 0x8000_0000;
/// `inotify_add_watch` の受ける旗の全て (`ALL_INOTIFY_BITS`)。
const KNOWN: u32 = ALL_EVENTS | 0x2000 | 0x4000 | 0x8000 | ONLY_DIRECTORY | DONT_FOLLOW | EXCL_UNLINK | MASK_CREATE | MASK_ADD | 0x4000_0000 | ONESHOT;
/// `IN_NONBLOCK`・`IN_CLOEXEC`。
const NONBLOCK: u32 = 0o4000;
const CLOSE_ON_EXEC: u32 = 0o2_000_000;

/// `inotify_init1` の旗。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Setup {
    /// 待たない。
    pub nonblock: bool,
    /// `exec` で閉じる。
    pub close_on_exec: bool,
}

/// `inotify_init1` の旗。
#[derive(Clone, Copy, Debug)]
pub struct Flags(pub u32);

impl Flags {
    /// 旗を読む。
    ///
    /// # 契約
    /// - 拒む: 知らない旗は `Errno::Invalid`
    /// - 後: 二つの旗 @test(sake_linux_core::inotify::tests::only_two_flags_start_an_instance)
    pub const fn setup(self) -> Result<Setup, Errno> {
        if self.0 & !(NONBLOCK | CLOSE_ON_EXEC) != 0 {
            return Err(Errno::Invalid);
        }
        Ok(Setup { nonblock: self.0 & NONBLOCK != 0, close_on_exec: self.0 & CLOSE_ON_EXEC != 0 })
    }
}

/// `inotify_add_watch` の旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mask(u32);

impl Mask {
    /// 旗を確かめて読む。
    ///
    /// # 契約
    /// - 拒む: 知らない旗があるか、知っている旗が一つも無いか、`IN_MASK_ADD` と `IN_MASK_CREATE` の両方なら `Errno::Invalid`
    /// - 後: 旗 @test(sake_linux_core::inotify::tests::masks_are_checked_as_linux_does)
    pub const fn checked(bits: u32) -> Result<Mask, Errno> {
        if bits & !KNOWN != 0 || bits & KNOWN == 0 || bits & (MASK_ADD | MASK_CREATE) == MASK_ADD | MASK_CREATE {
            return Err(Errno::Invalid);
        }
        Ok(Mask(bits))
    }

    /// ディレクトリだけを見張る (`IN_ONLYDIR`)。
    ///
    /// # 契約
    /// - 後: 旗の通り @test(sake_linux_core::inotify::tests::masks_are_checked_as_linux_does)
    #[must_use]
    pub const fn only_directory(self) -> bool {
        self.0 & ONLY_DIRECTORY != 0
    }

    /// 最後のシンボリックリンクをたどる (`IN_DONT_FOLLOW` が無い)。
    ///
    /// # 契約
    /// - 後: 旗の通り @test(sake_linux_core::inotify::tests::masks_are_checked_as_linux_does)
    #[must_use]
    pub const fn follows(self) -> bool {
        self.0 & DONT_FOLLOW == 0
    }

    pub(super) const fn has(self, bit: u32) -> bool {
        self.0 & bit != 0
    }

    /// 出来事の旗 `bits` を頼んでいるか。
    pub(super) const fn asks(self, bits: u32) -> bool {
        self.0 & bits & ALL_EVENTS != 0
    }

    /// 同じファイルをもう一度見張るときの旗。
    pub(super) const fn replaced_by(self, next: Mask) -> Mask {
        if next.0 & MASK_ADD != 0 { Mask(self.0 | next.0) } else { next }
    }
}
