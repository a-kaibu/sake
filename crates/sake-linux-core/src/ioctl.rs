//! `ioctl` の命令の番号の分け方。

use crate::errno::Errno;

/// 分け合わせる二つの記述子の指すものの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kinds {
    /// どちらかがディレクトリ。
    Directory,
    /// どちらも普通のファイル。
    Files,
    /// ディレクトリは無く、普通のファイルでないものがある。
    Other,
}

/// 分け合わせを頼まれた二つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    /// 同じ所に置かれている。
    pub same_mount: bool,
    /// 種類。
    pub kinds: Kinds,
    /// 元は読めて、先は追記でなく書ける。
    pub open: bool,
}

/// `FICLONE` の答え。sake のどのファイルシステムも内容を分け合えないので、いつも断り、順は Linux の通り。
///
/// # 契約
/// - 後: 所が違えば EXDEV、ディレクトリは EISDIR、普通のファイルでなければ EINVAL、向きが合わなければ EBADF、他は EOPNOTSUPP @test(sake-linux-core ioctl::tests::clones_are_refused_in_the_order_of_linux)
#[must_use]
pub const fn clone_refusal(Pair { same_mount, kinds, open }: Pair) -> Errno {
    match (same_mount, kinds, open) {
        (false, _, _) => Errno::CrossDevice,
        (true, Kinds::Directory, _) => Errno::IsDirectory,
        (true, Kinds::Other, _) => Errno::Invalid,
        (true, Kinds::Files, false) => Errno::BadDescriptor,
        (true, Kinds::Files, true) => Errno::NotSupported,
    }
}

/// 別のファイルの内容を分け合わせる命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cloning {
    /// `FICLONE`: 引数は写す元の記述子。
    Whole,
    /// `FICLONERANGE`: 引数は `struct file_clone_range` の番地。
    Range,
}

/// 内容を分け合わせる命令なら、その引数の形。
///
/// # 契約
/// - 後: `FICLONE` と `FICLONERANGE` だけ @test(processes_behave_like_linux)
#[must_use]
pub const fn cloning(command: u32) -> Option<Cloning> {
    match command {
        0x4004_9409 => Some(Cloning::Whole),
        0x4020_940D => Some(Cloning::Range),
        _ => None,
    }
}

/// `command` が、ある装置だけが知る命令か。その装置でない記述子は知らない命令として断る
/// (普通の利用者で測った: `guest/linux/process.c` の場面 `device_commands`)。
///
/// # 契約
/// - 後: 命令の 2 バイト目が装置の組の番号なら `true` @test(processes_behave_like_linux)
#[must_use]
pub const fn for_a_device(command: u32) -> bool {
    let [_, family, ..] = command.to_le_bytes();
    // フロッピー、HDIO、ブロック装置、コンソール (0x4B と 0x56)、loop、watchdog、RTC の組。
    matches!(family, 0x02 | 0x03 | 0x12 | 0x4B | 0x4C | 0x56 | 0x57 | 0x70)
}

#[cfg(test)]
mod tests;
