//! ファイルとフォルダーの DACL の継承。
//!
//! 名前で付ける DACL が対象に置かれる形と、親の DACL から子が受け継ぐ項目を作る (測った形は guest/namedsec.golden)。

mod opened;
mod record;
pub use self::opened::{LIST, ADD_FILE, ADD_FOLDER, DELETE_CHILD, DELETE, Opened, Above};
pub use self::record::{Parts, Protection, Record, Descriptor, listed};

use sake_save::Save;

use crate::access::Mapping;

/// 子のファイルに受け継がせる (OBJECT_INHERIT_ACE)。
pub const OBJECTS: u8 = 1;
/// 子のフォルダーに受け継がせる (CONTAINER_INHERIT_ACE)。
pub const CONTAINERS: u8 = 2;
/// 子の先へは受け継がせない (NO_PROPAGATE_INHERIT_ACE)。
pub const NO_PROPAGATE: u8 = 4;
/// 受け継がせるだけで、この対象には効かない (INHERIT_ONLY_ACE)。
pub const INHERIT_ONLY: u8 = 8;
/// 親から受け継いだ (INHERITED_ACE)。
pub const INHERITED: u8 = 0x10;

/// ファイルの GENERIC_MAPPING。
pub const FILES: Mapping = Mapping { read: 0x0012_0089, write: 0x0012_0116, execute: 0x0012_00A0, all: 0x001F_01FF };

/// 総称の権利の 4 ビット。
const GENERIC: u32 = 0xF000_0000;
/// CREATOR OWNER (S-1-3-0)。
const CREATOR_OWNER: &[u8] = &[1, 1, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0];
/// CREATOR GROUP (S-1-3-1)。
const CREATOR_GROUP: &[u8] = &[1, 1, 0, 0, 0, 0, 0, 3, 1, 0, 0, 0];

/// 許すか拒む一つの項目。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Ace {
    /// 種類 (許す・拒む)。
    #[save(1)]
    pub kind: u8,
    /// 継承の旗。
    #[save(2)]
    pub flags: u8,
    /// 権利。
    #[save(3)]
    pub mask: u32,
    /// 相手の SID のバイト。
    #[save(4)]
    pub sid: Vec<u8>,
}

/// 対象の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Node {
    /// ファイル。子を持たない。
    File,
    /// フォルダー。
    Folder,
}

/// 対象の所有者と組。CREATOR OWNER と CREATOR GROUP はこれに置き換わる。
#[derive(Clone, Copy, Debug)]
pub struct Owners<'a> {
    /// 所有者の SID。
    pub owner: &'a [u8],
    /// 組の SID。
    pub group: &'a [u8],
}

impl Owners<'_> {
    /// `sid` がこの対象で指す SID。
    fn resolve<'s>(&'s self, sid: &'s [u8]) -> &'s [u8] {
        if sid == CREATOR_OWNER {
            self.owner
        } else if sid == CREATOR_GROUP {
            self.group
        } else {
            sid
        }
    }
}

impl Ace {
    /// 対象に効くときに書き換わるか (総称の権利か、作った者を指す SID がある)。
    fn translates(&self) -> bool {
        self.mask & GENERIC != 0 || self.sid == CREATOR_OWNER || self.sid == CREATOR_GROUP
    }

    /// 対象に効く形 (旗は `flags`)。
    fn effective(&self, flags: u8, owners: Owners<'_>) -> Ace {
        Ace { kind: self.kind, flags, mask: FILES.map(self.mask), sid: owners.resolve(&self.sid).to_vec() }
    }

    /// 旗だけを替えた項目。
    fn flagged(&self, flags: u8) -> Ace {
        Ace { flags, ..self.clone() }
    }
}

/// 名前で付けた項目 `given` が、対象に置かれる形。
///
/// # 契約
/// - 拒む: ファイルに置く受け継がせるだけの項目は、測っていないので `None`
/// - 後: 受け継いだ印は落ちる。ファイルでは継承の旗が落ちる。書き換わる項目で受け継がせるものは、効く項目と元の項目の二つになる
#[must_use]
pub fn settled(given: &[Ace], node: Node, owners: Owners<'_>) -> Option<Vec<Ace>> {
    let mut placed = Vec::new();
    for ace in given {
        let flags = ace.flags & !INHERITED;
        match node {
            Node::File if flags & INHERIT_ONLY != 0 => return None,
            Node::File if ace.translates() => placed.push(ace.effective(0, owners)),
            Node::File => placed.push(ace.flagged(0)),
            Node::Folder if flags & INHERIT_ONLY != 0 || !ace.translates() => placed.push(ace.flagged(flags)),
            Node::Folder if flags & (OBJECTS | CONTAINERS) == 0 => placed.push(ace.effective(flags, owners)),
            Node::Folder => {
                placed.push(ace.effective(0, owners));
                placed.push(ace.flagged(flags | INHERIT_ONLY));
            }
        }
    }
    Some(placed)
}

/// 親の DACL `parent` から、子が受け継ぐ項目。
///
/// # 契約
/// - 後: 項目は親の順で、全てに受け継いだ印が付く。ファイルの子の項目は継承の旗を持たない
#[must_use]
pub fn inherited(parent: &[Ace], node: Node, owners: Owners<'_>) -> Vec<Ace> {
    let mut child = Vec::new();
    for ace in parent {
        let objects = ace.flags & OBJECTS != 0;
        let containers = ace.flags & CONTAINERS != 0;
        let stops = ace.flags & NO_PROPAGATE != 0;
        let carried = ace.flags & (OBJECTS | CONTAINERS);
        match node {
            Node::File if objects => child.push(ace.effective(INHERITED, owners)),
            Node::Folder if containers && stops => child.push(ace.effective(INHERITED, owners)),
            Node::Folder if containers && ace.translates() => {
                child.push(ace.effective(INHERITED, owners));
                child.push(ace.flagged(INHERITED | carried | INHERIT_ONLY));
            }
            Node::Folder if containers => child.push(ace.effective(INHERITED | carried, owners)),
            Node::Folder if objects && !stops => child.push(ace.flagged(INHERITED | OBJECTS | INHERIT_ONLY)),
            Node::File | Node::Folder => {}
        }
    }
    child
}

#[cfg(test)]
mod tests;
