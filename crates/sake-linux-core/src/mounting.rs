//! `mount` と `umount2` の引数の判断。順は Linux の `fs/namespace.c` の `path_mount` と同じ。

use crate::errno::Errno;
use crate::volume::Settings;

/// `MS_NOSUID`。
const NOSUID: u32 = 2;
/// `MS_NODEV`。
const NODEV: u32 = 4;
/// `MS_RDONLY`。
const RDONLY: u32 = 1;
/// `MS_NOEXEC`。
const NOEXEC: u32 = 8;
/// `MS_REMOUNT`。
const REMOUNT: u32 = 32;
/// `MS_BIND`。
const BIND: u32 = 4096;
/// `MS_MOVE`。
const MOVE: u32 = 8192;
/// `MS_REC`。
const REC: u32 = 16384;
/// `MS_SILENT`。
const SILENT: u32 = 32768;
/// `MS_UNBINDABLE`。
const UNBINDABLE: u32 = 1 << 17;
/// `MS_PRIVATE`。
const PRIVATE: u32 = 1 << 18;
/// `MS_SLAVE`。
const SLAVE: u32 = 1 << 19;
/// `MS_SHARED`。
const SHARED: u32 = 1 << 20;
/// `MS_RELATIME` (何も指定しないときの読んだ時刻の扱い)。
const RELATIME: u32 = 1 << 21;
/// 古い呼び方の、上の 16 ビットの印 (`MS_MGC_VAL`)。
const MAGIC: u32 = 0xC0ED_0000;
const MAGIC_MASK: u32 = 0xFFFF_0000;
/// `MNT_FORCE`。
const FORCE: u32 = 1;
/// `MNT_DETACH`。
const DETACH: u32 = 2;
/// `MNT_EXPIRE`。
const EXPIRE: u32 = 4;

/// 断る理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Declined {
    /// Linux も断る。
    Errno(Errno),
    /// 扱わない使い方。
    Unsupported,
}

/// `mount` の旗の頼むこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// 繋ぎの伝わり方を、伝わらない形 (private か slave) にする。この機械には伝わる繋ぎが無いので、繋ぎは変わらない。
    Isolate,
    /// 在る所を別の所にも繋ぐ。
    Bind {
        /// `MS_REC`。
        recursive: bool,
    },
    /// 在る繋ぎの旗を付け直す (`MS_REMOUNT|MS_BIND`)。
    Remount(Settings),
    /// 新しいファイルシステムを繋ぐ。
    New {
        /// `MS_NOSUID`。
        nosuid: bool,
        /// `MS_NODEV`。
        nodev: bool,
        /// `MS_NOEXEC`。
        noexec: bool,
    },
}

/// `mount` の旗 `flags` の頼むこと。
///
/// # 契約
/// - 拒む: 伝わり方の旗が二つ以上か他の旗があれば EINVAL。伝わる形にすること、付け直し、移すこと、他の設定は扱わない使い方
/// - 後: bind するか (他の旗は見ない)、伝わり方を変えるか、新しく繋ぐ @test(sake-linux-core mounting::tests::flags_follow_the_order_of_linux) @test(namespaces_look_like_linux)
///
/// # Errors
///
/// 断る理由。
pub const fn wanted(flags: u32) -> Result<Wanted, Declined> {
    let flags = if flags & MAGIC_MASK == MAGIC { flags & !MAGIC_MASK } else { flags };
    if flags & REMOUNT != 0 {
        // (`MS_BIND` の無い付け直しは置き場所のもので、扱わない)
        if flags & BIND == 0 || flags & !(REMOUNT | BIND | RDONLY | NOSUID | NODEV | NOEXEC | SILENT | RELATIME | REC) != 0 {
            return Err(Declined::Unsupported);
        }
        return Ok(Wanted::Remount(Settings { read_only: flags & RDONLY != 0, nosuid: flags & NOSUID != 0, nodev: flags & NODEV != 0, noexec: flags & NOEXEC != 0 }));
    }
    if flags & BIND != 0 {
        return Ok(Wanted::Bind { recursive: flags & REC != 0 });
    }
    let propagation = flags & (SHARED | PRIVATE | SLAVE | UNBINDABLE);
    if propagation != 0 {
        if flags & !(propagation | REC | SILENT) != 0 || !propagation.is_power_of_two() {
            return Err(Declined::Errno(Errno::Invalid));
        }
        return if propagation == PRIVATE || propagation == SLAVE { Ok(Wanted::Isolate) } else { Err(Declined::Unsupported) };
    }
    if flags & MOVE != 0 || flags & !(NOSUID | NODEV | NOEXEC | SILENT | RELATIME | REC) != 0 {
        return Err(Declined::Unsupported);
    }
    Ok(Wanted::New { nosuid: flags & NOSUID != 0, nodev: flags & NODEV != 0, noexec: flags & NOEXEC != 0 })
}

/// 繋ぐファイルシステムの種類 `kind` を確かめる。
///
/// # 契約
/// - 拒む: 無ければ EINVAL、この機械に無い種類は ENODEV、tmpfs でない在る種類は扱わない使い方
///
/// # Errors
///
/// 断る理由。
pub const fn temporary(kind: Option<&[u8]>) -> Result<(), Declined> {
    match kind {
        None => Err(Declined::Errno(Errno::Invalid)),
        Some(b"tmpfs") => Ok(()),
        Some(b"proc" | b"sysfs" | b"devtmpfs") => Err(Declined::Unsupported),
        Some(_) => Err(Declined::Errno(Errno::NoDevice)),
    }
}

/// tmpfs の設定の文字列 `data` の、根の権限。指定が無ければ 01777。
///
/// # 契約
/// - 拒む: 知らない設定と、8 進で読めない `mode` は EINVAL。大きさや持ち主などの他の設定は扱わない使い方
/// - 後: 最後の `mode` の下の 12 ビット @test(sake-linux-core mounting::tests::the_last_mode_wins)
///
/// # Errors
///
/// 断る理由。
pub fn root_mode(data: &[u8]) -> Result<u16, Declined> {
    let mut mode = 0o1777;
    for option in data.split(|&byte| byte == b',') {
        if option.is_empty() {
            continue;
        }
        if let Some(value) = option.strip_prefix(b"mode=") {
            mode = octal(value)?;
        } else {
            refuse(option.split(|&byte| byte == b'=').next())?;
        }
    }
    Ok(mode)
}

/// `mode` でない設定は、名前で断る理由を選ぶ。
const fn refuse(name: Option<&[u8]>) -> Result<(), Declined> {
    match name {
        Some(b"size" | b"nr_blocks" | b"nr_inodes" | b"uid" | b"gid" | b"huge" | b"mpol" | b"inode32" | b"inode64" | b"noswap" | b"quota" | b"usrquota" | b"grpquota") => Err(Declined::Unsupported),
        Some(_) | None => Err(Declined::Errno(Errno::Invalid)),
    }
}

/// 8 進の数の下の 12 ビット。数字が無いか、8 進でないか、32 ビットに収まらなければ EINVAL。
fn octal(text: &[u8]) -> Result<u16, Declined> {
    const INVALID: Declined = Declined::Errno(Errno::Invalid);
    let mut value = 0_u32;
    for &byte in text {
        if !(b'0'..=b'7').contains(&byte) || value > u32::MAX >> 3 {
            return Err(INVALID);
        }
        value = value << 3 | u32::from(byte & 7);
    }
    if text.is_empty() { Err(INVALID) } else { u16::try_from(value & 0o7777).map_err(|_| INVALID) }
}

/// `umount2` の旗の頼む外し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detach {
    /// 使う者が居れば断る。
    Idle,
    /// すぐに名前から外す (`MNT_DETACH`)。
    Lazy,
}

/// 権限を確かめた後の、`umount2` の旗 `flags` の頼む外し方。
///
/// # 契約
/// - 拒む: `MNT_EXPIRE` を他と合わせれば EINVAL、一つなら扱わない使い方。`MNT_FORCE` は始めの名前空間の権限が要るので EPERM
/// - 後: 外し方 @test(sake-linux-core mounting::tests::forced_and_expiring_unmounts_are_declined)
///
/// # Errors
///
/// 断る理由。
pub const fn detach(flags: u32) -> Result<Detach, Declined> {
    if flags & EXPIRE != 0 {
        return Err(if flags & (FORCE | DETACH) != 0 { Declined::Errno(Errno::Invalid) } else { Declined::Unsupported });
    }
    if flags & FORCE != 0 {
        return Err(Declined::Errno(Errno::NotPermitted));
    }
    Ok(if flags & DETACH != 0 { Detach::Lazy } else { Detach::Idle })
}

#[cfg(test)]
mod tests;
