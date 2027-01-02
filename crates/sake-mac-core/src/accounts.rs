//! `getpwuid_r` の答え (macOS 26 Intel、kikizake の組 dynamic)。このホストの利用者は特権の利用者と、実行している
//! 利用者 `sake` の二人。

use sake_num::Clamped as _;

/// `struct passwd` の大きさ。
pub const SIZE: usize = 72;
/// 入れ物が小さい (`ERANGE`)。
pub const TOO_SMALL: u8 = 34;

/// 特権の利用者の `pw_change` と `pw_expire` (macOS の書く値)。
const ROOT_CHANGE: u64 = 0x0102_0040_0000_0000;
const ROOT_EXPIRE: u64 = 0x7FF8_0000_0000;

/// 一人の利用者。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Account {
    /// `pw_name`・`pw_passwd`・`pw_class`・`pw_gecos`・`pw_dir`・`pw_shell`。
    strings: [&'static [u8]; 6],
    /// `pw_uid` と `pw_gid`。
    numbers: [u32; 2],
    /// `pw_change` と `pw_expire`。
    times: [u64; 2],
}

/// 尋ねた利用者と、実行している利用者。
#[derive(Clone, Copy, Debug)]
pub struct Lookup {
    /// 尋ねた番号。
    pub asked: u32,
    /// 実行している利用者の番号。
    pub user: u32,
    /// そのグループの番号。
    pub group: u32,
}

/// 番号の利用者。居なければ `None`。
///
/// # 契約
/// - 後: 0 は `root`、実行している番号は `sake`、他は居ない @test(only_two_users_exist)
#[must_use]
pub const fn account(lookup: Lookup) -> Option<Account> {
    if lookup.asked == 0 {
        Some(Account { strings: [b"root", b"*", b"", b"System Administrator", b"/var/root", b"/bin/sh"], numbers: [0, 0], times: [ROOT_CHANGE, ROOT_EXPIRE] })
    } else if lookup.asked == lookup.user {
        Some(Account { strings: [b"sake", b"********", b"", b"sake", b"/Users/sake", b"/bin/zsh"], numbers: [lookup.user, lookup.group], times: [0, 0] })
    } else {
        None
    }
}

/// 実行している利用者の番号。
#[derive(Clone, Copy, Debug)]
pub struct Runner {
    /// 利用者の番号。
    pub user: u32,
    /// そのグループの番号。
    pub group: u32,
}

/// 名前の利用者。居なければ `None`。
///
/// # 契約
/// - 後: `root` と、実行している利用者の `sake` @test(names_find_the_same_users)
#[must_use]
pub const fn named(name: &[u8], runner: Runner) -> Option<Account> {
    let asked = match name {
        b"root" => 0,
        b"sake" => runner.user,
        _ => return None,
    };
    account(Lookup { asked, user: runner.user, group: runner.group })
}

/// 呼んだ側の文字列の入れ物。
#[derive(Clone, Copy, Debug)]
pub struct Room {
    /// 番地。
    pub at: u64,
    /// 大きさ。
    pub size: u64,
}

/// `struct passwd` と、それの指す文字列。
#[derive(Debug, PartialEq, Eq)]
pub struct Written {
    /// `struct passwd` のバイト。
    pub entry: Vec<u8>,
    /// 入れ物の始めから置く、0 で終わる文字列。
    pub strings: Vec<u8>,
}

/// `account` を、文字列を `room` に置く形にする。入らなければ `None` (ERANGE)。
///
/// # 契約
/// - 後: 文字列と終わりの 0 の合計が入れば、指す先は入れ物の中の順の文字列 @test(the_entry_points_at_its_strings)
#[must_use]
pub fn written(account: &Account, room: Room) -> Option<Written> {
    let mut strings = Vec::new();
    let mut pointers = [0; 6];
    for (pointer, text) in pointers.iter_mut().zip(account.strings) {
        *pointer = room.at.saturating_add(u64::clamped(strings.len()));
        strings.extend_from_slice(text);
        strings.push(0);
    }
    if u64::clamped(strings.len()) > room.size {
        return None;
    }
    let [name, password, class, full, directory, shell] = pointers;
    let [user, group] = account.numbers;
    let [change, expire] = account.times;
    let numbers = u64::from(user) | u64::from(group) << 32;
    let entry = [name, password, numbers, change, class, full, directory, shell, expire].iter().flat_map(|word| word.to_le_bytes()).collect();
    Some(Written { entry, strings })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn only_two_users_exist(asked: u32, user: u32, group: u32) {
            let found = account(Lookup { asked, user, group });
            prop_assert_eq!(found.is_some(), asked == 0 || asked == user);
        }

        #[test]
        fn names_find_the_same_users(user in 1u32..1000, group: u32) {
            let runner = Runner { user, group };
            prop_assert_eq!(named(b"root", runner), account(Lookup { asked: 0, user, group }));
            prop_assert_eq!(named(b"sake", runner), account(Lookup { asked: user, user, group }));
            prop_assert_eq!(named(b"sake-nobody-here", runner), None);
        }

        #[test]
        fn the_entry_points_at_its_strings(root: bool, at in 0u64..1 << 47, size in 0u64..100) {
            let found = account(Lookup { asked: if root { 0 } else { 501 }, user: 501, group: 20 }).unwrap();
            let needed: usize = found.strings.iter().map(|text| text.len().saturating_add(1)).sum();
            match written(&found, Room { at, size }) {
                None => prop_assert!(size < u64::clamped(needed)),
                Some(done) => {
                    prop_assert!(size >= u64::clamped(needed));
                    prop_assert_eq!(done.entry.len(), SIZE);
                    for (slot, text) in [0, 8, 32, 40, 48, 56].into_iter().zip(found.strings) {
                        let pointer = u64::from_le_bytes(*done.entry[slot..].first_chunk().unwrap());
                        let start = usize::clamped(pointer.saturating_sub(at));
                        prop_assert_eq!(&done.strings[start..start.saturating_add(text.len())], text);
                        prop_assert_eq!(done.strings[start.saturating_add(text.len())], 0);
                    }
                }
            }
        }
    }

    #[test]
    fn root_needs_forty_seven_bytes() {
        let root = account(Lookup { asked: 0, user: 501, group: 20 }).unwrap();
        assert_eq!(written(&root, Room { at: 0, size: 46 }), None);
        assert!(written(&root, Room { at: 0, size: 47 }).is_some());
    }
}
