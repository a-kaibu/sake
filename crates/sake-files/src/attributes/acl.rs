//! `system.posix_acl_access`・`system.posix_acl_default` の値の読み方 (posix_acl_xattr)。

use crate::Refusal;

#[cfg(test)]
mod tests;

/// 値の版。
const VERSION: u32 = 2;
/// 持ち主。
const OWNER: u16 = 0x01;
/// 名指しの利用者。
const NAMED_USER: u16 = 0x02;
/// 持ち主のグループ。
const GROUP: u16 = 0x04;
/// 名指しのグループ。
const NAMED_GROUP: u16 = 0x08;
/// 名指しと持ち主のグループの上限。
const MASK: u16 = 0x10;
/// その他。
const OTHER: u16 = 0x20;

/// 値の表すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AccessList {
    /// 項目が無い (取り除くのと同じ)。
    Empty,
    /// 持ち主・持ち主のグループ・その他だけで、権限の下の 9 ビットと同じもの。
    Mode(u16),
    /// 名指しの利用者かグループか上限を持つもの。
    Extended,
}

/// 並びの中の、次に来てよい項目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wanted {
    Owner,
    UsersThenGroup,
    GroupsThenOther,
    Nothing,
}

/// 値 `value` の表すもの。
///
/// # 契約
/// - 拒む: 版が違えば `Refusal::NotSupported`、長さか項目の種類・順・数・権限・番号が正しくなければ `Refusal::Invalid`
/// - 後: 三つの項目だけなら権限 @test(sake-files attributes::acl::tests::the_three_entries_are_the_mode) @test(sake-files attributes::acl::tests::named_entries_need_a_mask)
pub(crate) fn parse(value: &[u8]) -> Result<AccessList, Refusal> {
    let (header, entries) = value.split_first_chunk::<4>().ok_or(Refusal::Invalid)?;
    if u32::from_le_bytes(*header) != VERSION {
        return Err(Refusal::NotSupported);
    }
    let (entries, rest) = entries.as_chunks::<8>();
    if !rest.is_empty() {
        return Err(Refusal::Invalid);
    }
    if entries.is_empty() {
        return Ok(AccessList::Empty);
    }
    let (mut wanted, mut mode, mut named, mut masked) = (Wanted::Owner, 0_u16, false, false);
    for &[a, b, c, d, e, f, g, h] in entries {
        let (tag, rights, id) = (u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]), u32::from_le_bytes([e, f, g, h]));
        if rights & !7 != 0 {
            return Err(Refusal::Invalid);
        }
        wanted = match (wanted, tag) {
            (Wanted::Owner, OWNER) => {
                mode |= rights << 6;
                Wanted::UsersThenGroup
            }
            (Wanted::UsersThenGroup, NAMED_USER) | (Wanted::GroupsThenOther, NAMED_GROUP) if id != u32::MAX => {
                named = true;
                wanted
            }
            (Wanted::UsersThenGroup, GROUP) => {
                mode |= rights << 3;
                Wanted::GroupsThenOther
            }
            (Wanted::GroupsThenOther, MASK) if !masked => {
                masked = true;
                Wanted::GroupsThenOther
            }
            (Wanted::GroupsThenOther, OTHER) => {
                mode |= rights;
                Wanted::Nothing
            }
            _ => return Err(Refusal::Invalid),
        };
    }
    if wanted != Wanted::Nothing || (named && !masked) {
        return Err(Refusal::Invalid);
    }
    Ok(if named || masked { AccessList::Extended } else { AccessList::Mode(mode) })
}
