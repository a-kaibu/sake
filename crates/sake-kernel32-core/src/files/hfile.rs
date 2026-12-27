//! `_lopen` と `_lcreat` の引数を CreateFileA の引数にする計算。

use super::open::{GENERIC_READ, GENERIC_WRITE};

#[cfg(kani)]
mod proofs;

/// FILE_SHARE_READ。
pub const SHARE_READ: u32 = 1;
/// FILE_SHARE_WRITE。
pub const SHARE_WRITE: u32 = 2;
/// `_lopen` の共有を表すビット。
const SHARE_BITS: u32 = 0x70;
/// `_lcreat` で測った属性 (guest/lfile.golden の lcreat.attributes)。
const CREATE_ATTRIBUTES: u32 = 0x1 | 0x2 | 0x4 | VOLUME_LABEL | 0x10 | 0x20 | 0x80 | 0x100;
/// MS-DOS のボリュームのラベルの属性。Windows は読み捨てる (guest/lfile.golden の lcreat.attributes=8)。
const VOLUME_LABEL: u32 = 0x8;

/// CreateFileA に渡す権利と共有。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opening {
    /// GENERIC_READ と GENERIC_WRITE。
    pub access: u32,
    /// [`SHARE_READ`] と [`SHARE_WRITE`]。
    pub share: u32,
}

/// `_lopen` の開き方 `mode` の、CreateFileA の権利と共有。
///
/// # 契約
/// - 後: 権利は、ビット 1 があれば読み書き、無くてビット 0 があれば書くだけ、他は読むだけ。共有は、OF_SHARE_EXCLUSIVE (0x10) なら無し、OF_SHARE_DENY_WRITE (0x20) なら読み、OF_SHARE_DENY_READ (0x30) なら書き、他 (0 と 0x40 以上) は読み書き。どちらも消す共有は許さず、他のビットは見ない @kani(hfile_open_modes) @test(sake::guests lfile::the_default_host_matches_windows)
#[must_use]
pub const fn open_mode(mode: u32) -> Opening {
    let access = match (mode & 2 != 0, mode & 1 != 0) {
        (true, _) => GENERIC_READ | GENERIC_WRITE,
        (false, true) => GENERIC_WRITE,
        (false, false) => GENERIC_READ,
    };
    let share = match mode & SHARE_BITS {
        0x10 => 0,
        0x20 => SHARE_READ,
        0x30 => SHARE_WRITE,
        _ => SHARE_READ | SHARE_WRITE,
    };
    Opening { access, share }
}

/// `_lcreat` の属性 `attributes` の、CreateFileA に渡す値。
///
/// # 契約
/// - 拒む: 測っていない属性があれば `None`
/// - 後: MS-DOS のラベルのビットだけを落とした値 @kani(hfile_created_attributes) @test(sake::guests lfile::the_default_host_matches_windows)
#[must_use]
pub const fn created_attributes(attributes: u32) -> Option<u32> {
    if attributes & !CREATE_ATTRIBUTES == 0 { Some(attributes & !VOLUME_LABEL) } else { None }
}
