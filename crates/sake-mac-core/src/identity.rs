//! ホストの名乗り (`uname`) と、利用者・グループ・プロセスの組の切り替え (macOS 26 Intel、kikizake の組 dynamic)。

use sake_num::Clamped as _;

/// `struct utsname` の欄の大きさ。
pub const FIELD: usize = 256;
/// このホストの名前 (`uname` の `nodename` と `gethostname`)。
pub const HOSTNAME: &[u8] = b"sake";
/// `uname` が名乗る OS の版。
pub const RELEASE: &[u8] = b"25.6.0";
/// `utsname` の欄を順に: sysname・nodename・release・version・machine。
const FIELDS: [&[u8]; 5] = [
    b"Darwin",
    HOSTNAME,
    RELEASE,
    b"Darwin Kernel Version 25.6.0: Mon Oct 12 00:33:09 PDT 2026; root:xnu-12377.161.15.701.48~2/RELEASE_X86_64",
    b"x86_64",
];
/// 権利が無い (`EPERM`)。
pub const NOT_PERMITTED: u8 = 1;
/// そのプロセスは無い (`ESRCH`)。
pub const NO_PROCESS: u8 = 3;

/// `uname` の書く `struct utsname`。
///
/// # 契約
/// - 後: 五つの欄に 0 で終わる名前 @test(every_field_is_a_name)
#[must_use]
pub fn utsname() -> Vec<u8> {
    let mut data = Vec::new();
    for (at, name) in FIELDS.iter().enumerate() {
        data.extend_from_slice(name);
        data.resize(FIELD.saturating_mul(at.saturating_add(1)), 0);
    }
    data
}

/// `gethostname(name, length)` の書くバイト。長さに入らない名前は切り詰めて 0 で終わり、長さ 0 には何も書かない。
///
/// # 契約
/// - 後: 長さを超えず、空でなければ 0 で終わる名前の始め @test(a_host_name_never_overruns_its_buffer)
#[must_use]
pub fn hostname(length: u64) -> Vec<u8> {
    let length = usize::clamped(length);
    let mut data: Vec<u8> = HOSTNAME.iter().copied().take(length.saturating_sub(1)).collect();
    if length > 0 {
        data.push(0);
    }
    data
}

/// `setuid`・`setgid` の呼び出し。
#[derive(Clone, Copy, Debug)]
pub struct Change {
    /// 今の番号。
    pub current: u32,
    /// 求める番号。
    pub asked: u32,
}

/// 特権の無いプロセスは、今の番号にしか替えられない。
///
/// # 契約
/// - 後: 同じ番号は受け、ほかは `EPERM` @test(only_its_own_number_is_taken)
///
/// # Errors
/// 違う番号なら [`NOT_PERMITTED`]。
pub const fn become_number(Change { current, asked }: Change) -> Result<(), u8> {
    if current == asked { Ok(()) } else { Err(NOT_PERMITTED) }
}

/// `setpgid(process, group)` の呼び出し。
#[derive(Clone, Copy, Debug)]
pub struct Grouping {
    /// 呼んだプロセスの番号。
    pub own: u32,
    /// 移すプロセス (0 は呼んだもの)。
    pub process: u32,
    /// 移し先の組 (0 はプロセスの番号)。
    pub group: u32,
}

/// 子を持たないプロセスの `setpgid`。自分を自分の組にするだけを受ける。他の組へ移す形は確かめていないので `None`。
///
/// # 契約
/// - 後: 自分でないプロセスは `ESRCH` @test(only_itself_is_grouped)
#[must_use]
pub const fn grouped(Grouping { own, process, group }: Grouping) -> Option<Result<(), u8>> {
    if process != 0 && process != own {
        Some(Err(NO_PROCESS))
    } else if group == 0 || group == own {
        Some(Ok(()))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use sake_num::Clamped as _;

    use super::{Change, FIELD, FIELDS, Grouping, HOSTNAME, NO_PROCESS, NOT_PERMITTED, become_number, grouped, hostname, utsname};

    proptest! {
        #[test]
        fn a_host_name_never_overruns_its_buffer(length: u64) {
            let data = hostname(length);
            prop_assert!(data.len() <= usize::clamped(length));
            if let Some((&last, name)) = data.split_last() {
                prop_assert_eq!(last, 0);
                prop_assert!(HOSTNAME.starts_with(name));
            }
        }

        #[test]
        fn every_field_is_a_name(at in 0..5_usize) {
            let data = utsname();
            prop_assert_eq!(data.len(), 1280);
            let field = data.chunks(FIELD).nth(at).and_then(|field| field.split(|&byte| byte == 0).next());
            prop_assert_eq!(field, FIELDS.get(at).copied());
        }

        #[test]
        fn only_its_own_number_is_taken(current: u32, asked: u32) {
            let answer = become_number(Change { current, asked });
            prop_assert_eq!(answer, if current == asked { Ok(()) } else { Err(NOT_PERMITTED) });
        }

        #[test]
        fn only_itself_is_grouped(own in 1..5_u32, process in 0..5_u32, group in 0..5_u32) {
            let expected = if process != 0 && process != own {
                Some(Err(NO_PROCESS))
            } else {
                (group == 0 || group == own).then_some(Ok(()))
            };
            prop_assert_eq!(grouped(Grouping { own, process, group }), expected);
        }
    }
}
