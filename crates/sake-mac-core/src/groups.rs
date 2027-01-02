//! `getgrnam_r` の答え (macOS 26 Intel、kikizake の mac/objc/accounts.m)。このホストのグループは `wheel`・`daemon`・
//! `staff` で、利用者は `accounts` の二人。

use sake_num::Clamped as _;

use crate::accounts::Room;

/// `struct group` の大きさ。
pub const SIZE: usize = 32;

/// 一つのグループ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Group {
    name: &'static [u8],
    number: u32,
    members: &'static [&'static [u8]],
}

const GROUPS: [Group; 3] = [
    Group { name: b"wheel", number: 0, members: &[b"root"] },
    Group { name: b"daemon", number: 1, members: &[b"root"] },
    Group { name: b"staff", number: 20, members: &[b"root", b"sake"] },
];

/// 名前のグループ。無ければ `None`。
///
/// # 契約
/// - 後: 三つのグループだけがある @test(only_three_groups_exist)
#[must_use]
pub fn group(name: &[u8]) -> Option<Group> {
    GROUPS.iter().find(|group| group.name == name).copied()
}

/// `struct group` と、それの指す文字列。
#[derive(Debug, PartialEq, Eq)]
pub struct Written {
    /// `struct group` のバイト。
    pub entry: Vec<u8>,
    /// 入れ物の始めから置く、名前・パスワード・所属の番地の列と名前。
    pub strings: Vec<u8>,
}

/// `group` を、文字列を `room` に置く形にする。入らなければ `None` (ERANGE)。所属の番地の列は、名前とパスワードの
/// すぐ後に置く (揃えない)。
///
/// # 契約
/// - 後: 全部が入れば、指す先は入れ物の中の順の名前・`*`・所属の列 @test(the_entry_points_into_the_room)
#[must_use]
pub fn written(group: &Group, room: Room) -> Option<Written> {
    let mut strings = Vec::new();
    strings.extend_from_slice(group.name);
    strings.push(0);
    let password = room.at.saturating_add(u64::clamped(strings.len()));
    strings.extend_from_slice(b"*\0");
    let list = strings.len();
    // (番地の列は、終わりの 0 を含めて所属の数より一つ多い)
    let mut at = list.saturating_add(group.members.len().saturating_add(1).saturating_mul(8));
    let mut names = Vec::new();
    for member in group.members {
        strings.extend_from_slice(&room.at.saturating_add(u64::clamped(at)).to_le_bytes());
        names.extend_from_slice(member);
        names.push(0);
        at = at.saturating_add(member.len().saturating_add(1));
    }
    strings.extend_from_slice(&0_u64.to_le_bytes());
    strings.extend_from_slice(&names);
    if u64::clamped(strings.len()) > room.size {
        return None;
    }
    let members = room.at.saturating_add(u64::clamped(list));
    let entry = [room.at, password, u64::from(group.number), members].iter().flat_map(|word| word.to_le_bytes()).collect();
    Some(Written { entry, strings })
}

#[cfg(test)]
mod tests;
