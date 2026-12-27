//! 物が持つ記述子の記録 (持ち主・一覧・保護) と、子への継ぎ直し。

use sake_save::Save;

use crate::access::{Desired, Guarded, decide};
use crate::account::Account;

use super::{Ace, CONTAINERS, CREATOR_OWNER, FILES, INHERIT_ONLY, INHERITED, Node, OBJECTS, Owners, inherited, settled};

/// SECURITY_INFORMATION の引きたい部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parts {
    /// 所有者。
    pub owner: bool,
    /// 組。
    pub group: bool,
    /// DACL。
    pub dacl: bool,
}

/// DACL を付けるときの守りの指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protection {
    /// 指定しない (今の守りのまま)。
    Kept,
    /// 親から受け継がない。
    Protected,
    /// 親から受け継ぐ。
    Unprotected,
}

/// 一つのファイルかフォルダーの記述子。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Record {
    /// 所有者の SID。
    #[save(1)]
    pub owner: Vec<u8>,
    /// 組の SID。
    #[save(2)]
    pub group: Vec<u8>,
    /// フォルダーか。
    #[save(3)]
    pub folder: bool,
    /// 親から受け継がないか。
    #[save(4)]
    pub protected: bool,
    /// DACL。`None` は NULL の DACL。
    #[save(5)]
    pub dacl: Option<Vec<Ace>>,
}

/// Windows のデータ用のドライブの根の DACL (guest/namedsec.golden を測った機械の D:)。
fn root_list() -> Vec<Ace> {
    const ADMINISTRATORS: &[u8] = &[1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 0x20, 2, 0, 0];
    const SYSTEM: &[u8] = &[1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0];
    const USERS: &[u8] = &[1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 0x21, 2, 0, 0];
    const EVERYONE: &[u8] = &[1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0];
    let both = OBJECTS | CONTAINERS;
    [
        (both, 0x001F_01FF, ADMINISTRATORS),
        (both, 0x001F_01FF, SYSTEM),
        (both | INHERIT_ONLY, 0x1000_0000, CREATOR_OWNER),
        (both, 0x0012_00A9, USERS),
        (CONTAINERS, 0x4, USERS),
        (CONTAINERS | INHERIT_ONLY, 0x2, USERS),
        (0, 0x0012_00A9, EVERYONE),
    ]
    .into_iter()
    .map(|(flags, mask, sid)| Ace { kind: crate::acl::ALLOWED, flags, mask, sid: sid.to_vec() })
    .collect()
}

impl Record {
    /// ドライブの根。
    #[must_use]
    pub fn root(Owners { owner, group }: Owners<'_>) -> Record {
        Record { owner: owner.to_vec(), group: group.to_vec(), folder: true, protected: false, dacl: Some(root_list()) }
    }

    /// `parent` の下に作った `node` の記述子。
    ///
    /// # 契約
    /// - 拒む: 親が NULL の DACL か、受け継ぐ項目が一つも無いときの中身は測っていないので `None`
    #[must_use]
    pub fn born(parent: &Record, node: Node, owners: Owners<'_>) -> Option<Record> {
        let list = inherited(parent.dacl.as_deref()?, node, owners);
        (!list.is_empty()).then(|| Record { owner: owners.owner.to_vec(), group: owners.group.to_vec(), folder: node == Node::Folder, protected: false, dacl: Some(list) })
    }

    /// 自分の種類。
    #[must_use]
    pub const fn node(&self) -> Node {
        if self.folder { Node::Folder } else { Node::File }
    }

    /// 自分の所有者と組。
    fn owners(&self) -> Owners<'_> {
        Owners { owner: &self.owner, group: &self.group }
    }

    /// 親 `parent` の下で、DACL に `given` (`None` は NULL) を守り `protection` で付けた記述子。
    ///
    /// # 契約
    /// - 拒む: 守らない NULL の DACL、フォルダーの NULL の DACL、置けない項目 ([`settled`])、受け継ぐ親の NULL の DACL は `None`
    /// - 後: 守れば与えた項目をそのまま置き、守らなければ受け継いだ印の付いた項目を捨て、残りの後に親から受け継ぐ
    #[must_use]
    pub fn with_dacl(&self, given: Option<&[Ace]>, protection: Protection, parent: &Record) -> Option<Record> {
        let protected = match protection {
            Protection::Kept => self.protected,
            Protection::Protected => true,
            Protection::Unprotected => false,
        };
        let dacl = match given {
            None if !protected || self.folder => None?,
            None => None,
            Some(given) if protected => Some(settled(given, self.node(), self.owners())?),
            Some(given) => {
                let mut own = Vec::new();
                for ace in given {
                    if ace.flags & INHERITED == 0 {
                        own.push(ace.clone());
                    }
                }
                let mut list = settled(&own, self.node(), self.owners())?;
                list.extend(inherited(parent.dacl.as_deref()?, self.node(), self.owners()));
                Some(list)
            }
        };
        Some(Record { protected, dacl, ..self.clone() })
    }

    /// 親が `parent` に変わった後の記述子。
    ///
    /// # 契約
    /// - 拒む: 受け継ぐ親の NULL の DACL は `None`
    /// - 後: 守っていれば変わらない。他は、自分の項目の後に親から受け継ぐ
    #[must_use]
    pub fn repropagated(&self, parent: &Record) -> Option<Record> {
        if self.protected {
            return Some(self.clone());
        }
        self.with_dacl(Some(self.dacl.as_deref()?), Protection::Kept, parent)
    }

    /// 利用者がこの対象に `desired` の権利を全て持つか。
    ///
    /// # 契約
    /// - 拒む: 判定を測っていない一覧は `None`。利用者の基の組「None」の項目は判定を測っていないので、在っても無くても
    ///   答えが同じときだけ答える
    #[must_use]
    pub fn grants(&self, Desired(desired): Desired, elevated: bool) -> Option<bool> {
        if desired == 0 {
            return Some(true);
        }
        let decided = |record: &Record| {
            let acl = record.acl();
            let guarded = Guarded { owner: &record.owner, dacl: acl.as_deref() };
            decide(guarded, Desired(desired), FILES, elevated).ok().map(|decision| decision.status)
        };
        let Some(list) = &self.dacl else { return decided(self) };
        let none = Account::by_name("None")?.sid();
        let everyone = Account::by_name("Everyone")?.sid();
        let mut without = Vec::new();
        let mut counted = Vec::new();
        for ace in list {
            if ace.sid == none {
                counted.push(Ace { sid: everyone.clone(), ..ace.clone() });
            } else {
                without.push(ace.clone());
                counted.push(ace.clone());
            }
        }
        let without = Record { dacl: Some(without), ..self.clone() };
        let answer = decided(&without)?;
        (decided(&Record { dacl: Some(counted), ..self.clone() })? == answer).then_some(answer)
    }

    /// DACL の ACL のバイト。
    ///
    /// # 契約
    /// - 拒む: NULL の DACL と、64 KiB を超える一覧は `None`
    #[must_use]
    pub fn acl(&self) -> Option<Vec<u8>> {
        let aces = self.dacl.as_ref()?;
        let mut body = Vec::new();
        for ace in aces {
            body.extend([ace.kind, ace.flags]);
            body.extend(u16::try_from(ace.sid.len().checked_add(8)?).ok()?.to_le_bytes());
            body.extend(ace.mask.to_le_bytes());
            body.extend(&ace.sid);
        }
        let mut acl = vec![2, 0];
        acl.extend(u16::try_from(body.len().checked_add(crate::acl::HEAD)?).ok()?.to_le_bytes());
        acl.extend(u16::try_from(aces.len()).ok()?.to_le_bytes());
        acl.extend([0, 0]);
        acl.extend(body);
        Some(acl)
    }

    /// `parts` だけを持つ自己相対の記述子と、その中の所有者・組・DACL の位置 (無ければ 0)。
    ///
    /// # 契約
    /// - 拒む: [`Record::acl`] が 64 KiB を超えるときは `None`
    /// - 後: 頭の後に所有者・組・DACL の順で置く
    #[must_use]
    pub fn descriptor(&self, parts: Parts) -> Option<Descriptor> {
        let mut control: u16 = 0x8000;
        let mut body = Vec::new();
        let mut place = |bytes: &[u8]| -> Option<u32> {
            let at = u32::try_from(body.len().checked_add(20)?).ok()?;
            body.extend_from_slice(bytes);
            Some(at)
        };
        let owner = if parts.owner { place(&self.owner)? } else { 0 };
        let group = if parts.group { place(&self.group)? } else { 0 };
        let mut dacl = 0;
        if parts.dacl {
            control |= 0x4 | 0x400 | if self.protected { 0x1000 } else { 0 };
            if self.dacl.is_some() {
                dacl = place(&self.acl()?)?;
            }
        }
        let mut bytes = vec![1, 0];
        bytes.extend(control.to_le_bytes());
        for offset in [owner, group, 0, dacl] {
            bytes.extend(offset.to_le_bytes());
        }
        bytes.extend(body);
        Some(Descriptor { bytes, owner, group, dacl })
    }
}

/// 自己相対の記述子。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Descriptor {
    /// バイト。
    pub bytes: Vec<u8>,
    /// 所有者の位置。
    pub owner: u32,
    /// 組の位置。
    pub group: u32,
    /// DACL の位置。
    pub dacl: u32,
}

/// ゲストが渡した ACL `acl` (正しさを確かめたもの) の項目。
///
/// # 契約
/// - 拒む: 許すと拒むの他の種類の項目は `None`
#[must_use]
pub fn listed(acl: &[u8]) -> Option<Vec<Ace>> {
    crate::acl::entries(acl)?
        .into_iter()
        .map(|ace| {
            let (&[kind, flags, _, _, a, b, c, d], sid) = ace.split_first_chunk::<8>()?;
            let count = usize::from(*sid.get(1)?);
            let sid = sid.get(..count.checked_mul(4)?.checked_add(8)?)?;
            matches!(kind, crate::acl::ALLOWED | crate::acl::DENIED).then(|| Ace { kind, flags, mask: u32::from_le_bytes([a, b, c, d]), sid: sid.to_vec() })
        })
        .collect()
}
