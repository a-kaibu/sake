//! 拡張属性 (Linux の xattr)。特権の無い使う人が置けるのは `user.` の属性だけで、ものと一緒に残る。
//!
//! 判断の順は Linux の `fs/xattr.c` の `xattr_permission` の通り: 名前の区切りごとの決まり、権限、置き場所の扱い。

mod acl;

use crate::Links;
use self::acl::AccessList;
use crate::store::Store;
use crate::table::Target;
use crate::tree::{Body, NodeId, Origin, Reached, STICKY};
use crate::{Answer, Case, Failure, Files, Refusal};

/// 使う人の属性の区切り。
const USER: &[u8] = b"user.";
/// 管理者の属性の区切り。
const TRUSTED: &[u8] = b"trusted.";
/// 安全の仕組みの属性の区切り。
const SECURITY: &[u8] = b"security.";
/// 読む権限と書く権限。
const READ: u16 = 4;
const WRITE: u16 = 2;

/// 属性の名前の属する区切り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Space {
    /// `user.`。`named` は区切りの後に名前があるか。
    User { named: bool },
    /// `trusted.`。
    Trusted,
    /// `security.`。
    Security { named: bool },
    /// POSIX の ACL (`system.posix_acl_access`・`system.posix_acl_default`)。
    AccessList,
    /// どの区切りでもない。
    Other,
}

impl Space {
    fn of(name: &[u8]) -> Space {
        if let Some(rest) = name.strip_prefix(USER) {
            Space::User { named: !rest.is_empty() }
        } else if name.starts_with(TRUSTED) {
            Space::Trusted
        } else if let Some(rest) = name.strip_prefix(SECURITY) {
            Space::Security { named: !rest.is_empty() }
        } else if name == b"system.posix_acl_access" || name == b"system.posix_acl_default" {
            Space::AccessList
        } else {
            Space::Other
        }
    }
}

/// 属性を持つもの。名前か記述子をたどった結果で、[`Files::carrier`] が作る。
#[derive(Clone, Debug)]
pub struct Carrier(Reached);

/// 置くときの、今の属性への条件 (`XATTR_CREATE`・`XATTR_REPLACE`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placing {
    /// 既にあれば断る。
    pub create: bool,
    /// 無ければ断る。
    pub replace: bool,
}

impl<S: Store> Files<S> {
    /// 名前の指すものを、属性を持つものとして引く。
    ///
    /// # 契約
    /// - 拒む: 無いか、たどれなければ `Refusal`
    /// - 後: 名前のもの。`follow` が `Keep` なら、最後のシンボリックリンクそのもの @test(processes_behave_like_linux)
    pub fn carrier(&mut self, path: crate::Path<'_>, follow: Links) -> Answer<Carrier> {
        self.reach(path, follow).map(Carrier)
    }

    /// 開いたものを、属性を持つものとして引く。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、名前の付くものでなければ `Failure::Unmeasured`
    /// - 後: 開いているもの @test(processes_behave_like_linux)
    pub fn carrier_open(&self, fd: i32) -> Answer<Carrier> {
        match self.table.description(fd)?.target {
            Target::Node(id) | Target::Fifo { node: id, .. } | Target::Terminal { node: id, .. } => self.reach_open(fd, id).map(Carrier),
            Target::PipeRead(_) | Target::PipeWrite(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) => Err(Failure::Unmeasured(Case::Outside)),
        }
    }

    /// カーネルが見せるためのもの (`/proc` の下) は、属性を置けない。
    fn keeps_attributes(&self, id: NodeId) -> Answer<bool> {
        Ok(match self.tree.node(id)?.origin {
            Origin::User | Origin::Shared | Origin::Devices | Origin::Temporary(_) => true,
            Origin::Processes | Origin::Settings | Origin::Descriptors(_) | Origin::Details(_) | Origin::NamespaceLinks | Origin::Namespaces | Origin::Threads | Origin::Thread | Origin::System => false,
        })
    }

    /// `user.` の属性は、普通のファイルとディレクトリだけが持つ。
    fn holds_user_attributes(&self, id: NodeId) -> Answer<bool> {
        Ok(match self.tree.node(id)?.body {
            // (`/proc` の内容を作るファイルも、普通のファイル)
            Body::File | Body::Directory(_) | Body::Told(..) => true,
            Body::Link(_) | Body::Magic(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Namespace(_) => false,
        })
    }

    /// ACL を持てるものか。シンボリックリンクと `/proc` の下は持てない。
    fn takes_access_lists(&self, id: NodeId) -> Answer<()> {
        if matches!(self.tree.node(id)?.body, Body::Link(_)) || !self.keeps_attributes(id)? {
            return Err(Refusal::NotSupported.into());
        }
        Ok(())
    }

    /// 呼んだ利用者が持ち主か。
    fn owns(&self, id: NodeId) -> Answer<()> {
        if self.tree.node(id)?.owner.user != self.own.identity.user {
            return Err(Refusal::NotPermitted.into());
        }
        Ok(())
    }

    /// 属性 `name` の値。
    ///
    /// # 契約
    /// - 拒む: 読む権限が無ければ `Refusal::Denied`、無ければ `Refusal::NoData`、扱わない区切りや置き場所なら `Refusal::NotSupported`
    /// - 後: 置いた値 @test(user_attributes_come_back)
    pub fn attribute(&self, of: &Carrier, name: &[u8]) -> Answer<&[u8]> {
        let Carrier(reached) = of;
        let id = reached.node;
        // (nsfs には属性を扱う口が無い)
        if self.immutable(id)? {
            return Err(Refusal::NotSupported.into());
        }
        let named = match Space::of(name) {
            Space::User { named } => {
                if !self.holds_user_attributes(id)? {
                    return Err(Refusal::NoData.into());
                }
                self.tree.permit(id, self.own, READ)?;
                named
            }
            Space::Trusted => return Err(Refusal::NoData.into()),
            Space::Security { named } => named,
            Space::AccessList => {
                if matches!(self.tree.node(id)?.body, Body::Link(_)) {
                    return Err(Refusal::NotSupported.into());
                }
                true
            }
            Space::Other => {
                self.tree.permit(id, self.own, READ)?;
                return Err(Refusal::NotSupported.into());
            }
        };
        if !self.keeps_attributes(id)? {
            return Err(Refusal::NotSupported.into());
        }
        if !named {
            return Err(Refusal::Invalid.into());
        }
        self.tree.node(id)?.attributes.get(name).map(|value| &**value).ok_or(Failure::Refused(Refusal::NoData))
    }

    /// 属性の名前を、0 で区切って並べたもの。名前の順。
    ///
    /// # 契約
    /// - 後: 置いてある全ての名前。読む権限は要らない @test(user_attributes_come_back)
    pub fn attribute_names(&self, of: &Carrier) -> Answer<Vec<u8>> {
        let Carrier(reached) = of;
        let id = reached.node;
        let mut names = Vec::new();
        for name in self.tree.node(id)?.attributes.keys() {
            names.extend_from_slice(name);
            names.push(0);
        }
        Ok(names)
    }

    /// `user.` の属性を書き換えてよいかを確かめ、名前があるかを返す。
    fn may_change_user_attribute(&self, id: NodeId) -> Answer<()> {
        if !self.holds_user_attributes(id)? {
            return Err(Refusal::NotPermitted.into());
        }
        let node = self.tree.node(id)?;
        if matches!(node.body, Body::Directory(_)) && node.mode & STICKY != 0 && node.owner.user != self.own.identity.user {
            return Err(Refusal::NotPermitted.into());
        }
        self.tree.permit(id, self.own, WRITE)
    }

    /// 属性を書き換えられるもの。読み取り専用の繋ぎと、変えられない節は断る。
    fn changeable<'a>(&self, Carrier(reached): &'a Carrier) -> Answer<&'a Reached> {
        self.tree.writable(reached.mount)?;
        if self.immutable(reached.node)? {
            return Err(Refusal::NotPermitted.into());
        }
        Ok(reached)
    }

    /// 属性 `name` に `value` を置く。
    ///
    /// # 契約
    /// - 拒む: 権限が無ければ `Refusal`、`placing` に合わなければ `Refusal::Exists`・`Refusal::NoData`、名指しのある ACL を置くのは `Failure::Unmeasured`
    /// - 後: [`Files::attribute`] が `value` を返し、状態を変えた時刻が残る @test(user_attributes_come_back)
    /// - 失敗: 何も変えない @test(a_refused_change_keeps_the_value)
    pub fn set_attribute(&mut self, of: &Carrier, name: &[u8], value: &[u8], placing: Placing) -> Answer<()> {
        let reached = self.changeable(of)?;
        let id = reached.node;
        let named = match Space::of(name) {
            Space::User { named } => {
                self.may_change_user_attribute(id)?;
                named
            }
            Space::Trusted | Space::Security { named: true } => return Err(Refusal::NotPermitted.into()),
            Space::Security { named: false } => return Err(Refusal::Invalid.into()),
            Space::AccessList => return self.set_access_list(reached, name, value),
            Space::Other => {
                self.tree.permit(id, self.own, WRITE)?;
                return Err(Refusal::NotSupported.into());
            }
        };
        if !self.keeps_attributes(id)? {
            return Err(Refusal::NotSupported.into());
        }
        if !named {
            return Err(Refusal::Invalid.into());
        }
        let there = self.tree.node(id)?.attributes.contains_key(name);
        if placing.create && there {
            return Err(Refusal::Exists.into());
        }
        if placing.replace && !there {
            return Err(Refusal::NoData.into());
        }
        self.tree.keep_attribute(reached, name, Some(value))
    }

    /// ACL を置く。三つの項目だけの ACL は権限の下の 9 ビットにして、属性は残さない (Linux の `posix_acl_update_mode`)。
    /// 置くときの条件 (`XATTR_CREATE`・`XATTR_REPLACE`) は見ない。
    fn set_access_list(&mut self, reached: &Reached, name: &[u8], value: &[u8]) -> Answer<()> {
        let id = reached.node;
        let list = acl::parse(value)?;
        let default = name == b"system.posix_acl_default";
        self.takes_access_lists(id)?;
        let node = self.tree.node(id)?;
        if default && !matches!(node.body, Body::Directory(_)) {
            return if list == AccessList::Empty { Ok(()) } else { Err(Refusal::Denied.into()) };
        }
        self.owns(id)?;
        match list {
            AccessList::Empty => Ok(()),
            AccessList::Mode(rights) if !default => {
                let mode = node.mode;
                self.change_mode(reached, (mode & !0o777) | rights)
            }
            AccessList::Mode(_) | AccessList::Extended => Err(Failure::Unmeasured(Case::AccessList)),
        }
    }

    /// 属性 `name` を除く。
    ///
    /// # 契約
    /// - 拒む: 権限が無ければ `Refusal`、無ければ `Refusal::NoData`
    /// - 後: 名前は並びに無く、状態を変えた時刻が残る @test(user_attributes_come_back)
    /// - 失敗: 何も変えない @test(a_refused_change_keeps_the_value)
    pub fn remove_attribute(&mut self, of: &Carrier, name: &[u8]) -> Answer<()> {
        let reached = self.changeable(of)?;
        let id = reached.node;
        let named = match Space::of(name) {
            Space::User { named } => {
                self.may_change_user_attribute(id)?;
                named
            }
            Space::Trusted | Space::Security { named: true } => return Err(Refusal::NotPermitted.into()),
            Space::Security { named: false } => return Err(Refusal::Invalid.into()),
            // (無い ACL を除くのは、持ち主なら何もせず終わる)
            Space::AccessList => {
                self.takes_access_lists(id)?;
                return self.owns(id);
            }
            Space::Other => {
                self.tree.permit(id, self.own, WRITE)?;
                return Err(Refusal::NotSupported.into());
            }
        };
        if !self.keeps_attributes(id)? {
            return Err(Refusal::NotSupported.into());
        }
        if !named {
            return Err(Refusal::Invalid.into());
        }
        if !self.tree.node(id)?.attributes.contains_key(name) {
            return Err(Refusal::NoData.into());
        }
        self.tree.keep_attribute(reached, name, None)
    }
}
