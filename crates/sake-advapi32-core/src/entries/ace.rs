//! 一覧の一つの項目の、読み・組み立て・書き戻し。

use sake_num::{Absent, OrAbsent as _};

use crate::sid::len as sid_len;

use super::{INHERITED, Trustee};

/// 項目の種類の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Family {
    /// 許し。
    Allow,
    /// 拒み。
    Deny,
    /// 監査。
    Audit,
    /// 警報。
    Alarm,
    /// 持ち主で相手にしない種類。
    Other,
}

/// 種類 `kind` の組と、型付きか。
pub(super) const fn family(kind: u8) -> (Family, bool) {
    match kind {
        0 => (Family::Allow, false),
        1 => (Family::Deny, false),
        2 => (Family::Audit, false),
        3 => (Family::Alarm, false),
        5 => (Family::Allow, true),
        6 => (Family::Deny, true),
        7 => (Family::Audit, true),
        8 => (Family::Alarm, true),
        _ => (Family::Other, false),
    }
}

/// 組 `wanted` の種類の番号 (型付きか `object`)。
pub(super) const fn kind_of(wanted: Family, object: bool) -> u8 {
    let plain: u8 = match wanted {
        Family::Allow | Family::Other => 0,
        Family::Deny => 1,
        Family::Audit => 2,
        Family::Alarm => 3,
    };
    // 型付きの種類は、素の種類の 5 つ後 (ACCESS_ALLOWED_OBJECT_ACE_TYPE から)。
    if object { plain.saturating_add(5) } else { plain }
}

/// 古い項目か足す項目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Ace {
    /// 種類。
    pub(super) kind: u8,
    /// 旗。
    pub(super) flags: u8,
    /// 権利。
    pub(super) mask: u32,
    /// 権利の後のバイト。
    pub(super) body: Vec<u8>,
    /// 古い一覧の、最初の許しより前の項目か。
    pub(super) leading: bool,
}

impl Ace {
    /// 一覧の先頭の項目を読み、残りと分ける。
    pub(super) fn split(bytes: &[u8]) -> Option<(Self, &[u8])> {
        let &[kind, flags, low, high, one, two, three, four] = bytes.first_chunk::<8>()?;
        let size = usize::from(u16::from_le_bytes([low, high]));
        let (ace, rest) = bytes.split_at_checked(size)?;
        Some((Self { kind, flags, mask: u32::from_le_bytes([one, two, three, four]), body: ace.get(8..)?.to_vec(), leading: false }, rest))
    }

    /// 足す項目。
    pub(super) fn new(wanted: Family, flags: u8, mask: u32, trustee: &Trustee) -> Self {
        let body = trustee.object.iter().flatten().chain(&trustee.sid).copied().collect();
        Self { kind: kind_of(wanted, trustee.object.is_some()), flags, mask, body, leading: false }
    }

    /// 項目のバイト数。
    pub(super) const fn size(&self) -> usize {
        self.body.len().saturating_add(8)
    }

    /// この項目の持ち主が `trustee` か。
    pub(super) fn held_by(&self, trustee: &Trustee) -> bool {
        let (held, object) = family(self.kind);
        if held == Family::Other || object != trustee.object.is_some() {
            return false;
        }
        let part = trustee.object.as_deref().absent_default(Absent::Omitted);
        let Some(sid) = self.body.strip_prefix(part) else { return false };
        sid.get(1).is_some_and(|&count| sid.get(..sid_len(count)) == Some(&trustee.sid[..]))
    }

    /// 引き継いだ項目か。
    pub(super) const fn inherited(&self) -> bool {
        self.flags & INHERITED != 0
    }

    pub(super) fn write(&self, into: &mut Vec<u8>) -> Option<()> {
        let [low, high] = u16::try_from(self.size()).ok()?.to_le_bytes();
        into.extend_from_slice(&[self.kind, self.flags, low, high]);
        into.extend_from_slice(&self.mask.to_le_bytes());
        into.extend_from_slice(&self.body);
        Some(())
    }
}
