//! 拡張属性の呼び出しの引数と答えの判断 (getxattr(2)・setxattr(2)・listxattr(2))。

use crate::errno::Errno;

/// 名前の最も長い長さ (`XATTR_NAME_MAX`)。
pub const NAME_MOST: usize = 255;
/// 値の最も長い長さ (`XATTR_SIZE_MAX`)。
const VALUE_MOST: u32 = 65_536;
/// 在ると断る (`XATTR_CREATE`)。
const CREATE: u32 = 1;
/// 無いと断る (`XATTR_REPLACE`)。
const REPLACE: u32 = 2;

/// 置くときの、今の属性への条件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Conditions {
    /// `XATTR_CREATE`。
    pub create: bool,
    /// `XATTR_REPLACE`。
    pub replace: bool,
}

/// `setxattr` の旗。
///
/// # 契約
/// - 拒む: 知らない旗は EINVAL
/// - 後: 二つの条件 @test(sake-linux-core xattr::tests::only_the_two_flags_are_known)
pub const fn conditions(flags: u32) -> Result<Conditions, Errno> {
    if flags & !(CREATE | REPLACE) != 0 {
        return Err(Errno::Invalid);
    }
    Ok(Conditions { create: flags & CREATE != 0, replace: flags & REPLACE != 0 })
}

/// 読んだ名前。`None` は `NAME_MOST` バイトまでに終わらなかったもの。
///
/// # 契約
/// - 拒む: 空か長すぎれば ERANGE
/// - 後: その名前 @test(sake-linux-core xattr::tests::names_have_a_length)
pub fn named(read: Option<Vec<u8>>) -> Result<Vec<u8>, Errno> {
    read.filter(|name| !name.is_empty() && name.len() <= NAME_MOST).ok_or(Errno::Range)
}

/// 置く値の長さ。
///
/// # 契約
/// - 拒む: 長すぎれば E2BIG
/// - 後: 読む長さ @test(sake-linux-core xattr::tests::values_have_a_length)
pub const fn value_length(size: u32) -> Result<u32, Errno> {
    if size > VALUE_MOST { Err(Errno::ArgumentsTooLong) } else { Ok(size) }
}

/// 長さ `length` の答えを、`room` バイトの所へ返すか。`room` が 0 なら長さだけを答える。
///
/// # 契約
/// - 拒む: 入りきらなければ ERANGE
/// - 後: 書くか @test(sake-linux-core xattr::tests::an_empty_room_only_asks_the_length)
pub fn written(length: usize, room: u32) -> Result<bool, Errno> {
    match usize::try_from(room) {
        Ok(0) => Ok(false),
        Ok(room) if room < length => Err(Errno::Range),
        // (番地の幅に収まらない大きさは、どの答えより大きい)
        Ok(_) | Err(std::num::TryFromIntError { .. }) => Ok(true),
    }
}

#[cfg(test)]
mod tests;
