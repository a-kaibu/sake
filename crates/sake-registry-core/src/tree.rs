//! キーの木: キーと値の持ち方。初めの形は [`crate::machine`]。

mod held;
mod overlay;
#[cfg(test)]
mod tests;

use crate::class::Class;
use sake_kernel32_core::ctype::upper;
use sake_kernel32_core::handles::key::KeyId;
use sake_ordered::BTreeMap;
use sake_save::Save;

use held::{Children, Values};

/// REG_SZ
pub const REG_SZ: u32 = 1;
/// REG_EXPAND_SZ
pub const REG_EXPAND_SZ: u32 = 2;
/// REG_DWORD
pub const REG_DWORD: u32 = 4;
/// REG_MULTI_SZ
pub const REG_MULTI_SZ: u32 = 7;

/// キーについて sake が知っていること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Known {
    /// 全て (ゲストが作ったキー)。
    All,
    /// 値の全てと並び (Windows の持つキーで、値を測ったもの)。並べた子の他の子は知らない。読むだけで、書くと消すは扱わない。
    Values,
    /// 子のキーの名前だけ: 並べた子 (中身は知らない) の他は無い。値と並びは知らない (Software)。
    Names,
    /// 並べた子があることだけ。他の子・持つ値の他の値・並びは知らない (根と会社のキー)。
    Partial,
    /// 子のキーの名前は全て知っていて、中身は知らない (Software\Classes)。表にある子は中身を測っていないので止め、表に無い名前は無い。
    Listed(Listed),
    /// 入れたアプリの鍵の親 (Uninstall)。在るかも中身も入れたアプリで変わるので、このキー自身と他の子は知らない。Inno Setup の鍵
    /// (名前が `_is1` で終わる) は、ゲストが作った (並べた) 子の他は無い (guest/unins.golden)。
    Installed,
}

/// 子の名前の表を持つキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Listed {
    /// HKEY_CURRENT_USER\Software\Classes
    UserClasses,
    /// HKEY_LOCAL_MACHINE\Software\Classes
    MachineClasses,
}

/// 文字列の値の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum TextKind {
    /// REG_SZ
    Plain,
    /// REG_EXPAND_SZ (読むときに展開しない)。
    Expand,
    /// REG_MULTI_SZ (0 で区切った文字列の並び)。
    Multi,
}

impl TextKind {
    /// 種類の番号。
    pub(crate) const fn code(self) -> u32 {
        match self {
            TextKind::Plain => REG_SZ,
            TextKind::Expand => REG_EXPAND_SZ,
            TextKind::Multi => REG_MULTI_SZ,
        }
    }
}

/// 値の中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(crate) enum Data {
    /// REG_SZ・REG_EXPAND_SZ (種類と UTF-16 の単位、A 版で書いた長さのまま)。
    Text(TextKind, Vec<u16>),
    /// REG_DWORD・REG_BINARY (種類とバイト)。
    Bytes(u32, Vec<u8>),
}

/// 値。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(crate) struct Value {
    /// 名前 (UTF-16 の単位。空は既定の値)。
    pub name: Vec<u16>,
    /// 中身。
    pub data: Data,
}

/// キー。
#[derive(Clone, Debug, Save)]
pub(crate) struct Node {
    /// 名前 (UTF-16 の単位)。
    pub name: Vec<u16>,
    /// 親のキー (根は `None`)。
    pub parent: Option<KeyId>,
    /// クラスの名前。
    pub class: Class,
    /// 中身をどこまで知っているか。
    pub known: Known,
    /// 揮発 (REG_OPTION_VOLATILE) のキーか。揮発のキーの子は全て揮発。
    pub volatile: bool,
    /// 子のキー。
    pub children: Children,
    /// 値。
    pub values: Values,
    /// 値の全てを知らないキーの、無いと測った値の名前。
    pub absent: Vec<String>,
    /// 子の全てを知らないキーの、無いと測った子の名前。
    pub missing: Vec<String>,
    /// 最後に書いた時刻 (1601 年からの 100 ナノ秒)。Windows の持つキーの時刻は測っていないので無い。
    pub written: Option<u64>,
}

/// 大文字と小文字を区別しない名前の比べ方 (大文字にした名前)。
///
/// # 契約
/// - 後: 各単位を測った大文字の表 ([`upper`]) で写した名前 @test(sake::guests regw::the_default_host_matches_windows)
pub(crate) fn folded(name: &[u16]) -> Vec<u16> {
    name.iter().map(|unit| upper(*unit)).collect()
}

/// ASCII の決まった名前の UTF-16 の単位。
pub(crate) fn units(name: &str) -> Vec<u16> {
    name.encode_utf16().collect()
}

/// キーを、再起動の後まで残すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lasting {
    /// 残す (REG_OPTION_NON_VOLATILE)。
    Kept,
    /// 残さない (REG_OPTION_VOLATILE)。
    Volatile,
}

/// 予め決まったキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Root {
    /// HKEY_CURRENT_USER
    User,
    /// HKEY_LOCAL_MACHINE
    Machine,
    /// 64 ビットの見え方 (KEY_WOW64_64KEY) の HKEY_LOCAL_MACHINE
    Machine64,
}

/// プロセスのレジストリ (キーの番号から引くキーの集まり)。
///
/// Windows の持つキーは、予め決まったキーを初めて引いたときに作る ([`Registry::root`])。他のキーの番号はそこからたどって
/// しか得られないので、作る前のキーを引く道は無い。
#[derive(Debug, Default, Save)]
pub struct Registry {
    nodes: BTreeMap<KeyId, Node>,
    next: u64,
    /// HKEY_CLASSES_ROOT の下で開いた重ねたキー (番号から引くのと、名前から引くの)。
    pub(crate) merged: crate::classes::Opened,
}

impl Registry {
    /// まだ一つもキーが無いか。
    ///
    /// # 契約
    /// - 後: 根を足す前だけ真 @test(sake-registry-core::machine tests::the_roots_are_planted_once)
    pub(crate) const fn is_bare(&self) -> bool {
        self.nodes.is_empty()
    }

    /// 子の全ては知らない根のキーを、決まった番号 `id` で足す。
    pub(crate) fn plant(&mut self, id: KeyId, name: &str) {
        self.next = self.next.max(id.0);
        self.nodes.insert(id, Node::new(units(name), None, Known::Partial));
    }

    /// `from` から名前 `names` をたどり、無いキーは子の全ては知らないキーとして足した先。
    pub(crate) fn path(&mut self, from: KeyId, names: &[&str]) -> KeyId {
        let mut at = from;
        for name in names {
            at = self.child_or_new(at, &units(name));
        }
        at
    }

    /// `parent` の子 `name`。無ければ子の全ては知らないキーとして足す。
    fn child_or_new(&mut self, parent: KeyId, name: &[u16]) -> KeyId {
        if let Some(id) = self.child(parent, name) {
            return id;
        }
        self.add(parent, name, Known::Partial)
    }

    /// `id` が `top` かその下のキーなら、`top` から `id` までの大文字にした名前の並び。
    pub(crate) fn path_from(&self, top: KeyId, id: KeyId) -> Option<Vec<Vec<u16>>> {
        let mut path = Vec::new();
        let mut at = id;
        while at != top {
            let node = self.node(at)?;
            path.push(folded(&node.name));
            at = node.parent?;
        }
        path.reverse();
        Some(path)
    }

    /// `parent` の子 `name` (大文字と小文字を区別しない)。
    pub(crate) fn child(&self, parent: KeyId, name: &[u16]) -> Option<KeyId> {
        self.node(parent)?.children.get(name)
    }

    /// `from` の子 `name` を `to` の下にも置く (二つの見え方で一つのキー)。
    pub(crate) fn share(&mut self, from: KeyId, to: KeyId, name: &[u16]) {
        if let Some(id) = self.child(from, name)
            && let Some(class) = self.node(id).map(|node| node.class.clone())
            && let Some(node) = self.nodes.get_mut(&to)
        {
            node.children.insert(name, id, &class);
        }
    }

    /// `parent` の子 `name` を、子の名前の表 `list` を持つキーにする (無ければ足す)。
    pub(crate) fn list(&mut self, parent: KeyId, name: &[u16], list: Listed) {
        match self.child(parent, name) {
            Some(id) => {
                if let Some(node) = self.nodes.get_mut(&id) {
                    node.known = Known::Listed(list);
                }
            }
            None => {
                self.add(parent, name, Known::Listed(list));
            }
        }
    }

    /// 番号のキー。
    pub(crate) fn node(&self, id: KeyId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    /// 番号のキー (書き換えられる形)。
    pub(crate) fn node_mut(&mut self, id: KeyId) -> Option<&mut Node> {
        self.nodes.get_mut(&id)
    }

    /// 子のキーを足す (親が無ければ根のように親の無いキーになる)。揮発のキーの子は揮発になる。
    pub(crate) fn add(&mut self, parent: KeyId, name: &[u16], known: Known) -> KeyId {
        self.add_lasting(parent, name, (known, Lasting::Kept, Class::default()))
    }

    /// `lasting` とクラスを選んで子のキーを足す。揮発のキーの子は `lasting` に関わらず揮発。
    pub(crate) fn add_lasting(&mut self, parent: KeyId, name: &[u16], (known, lasting, class): (Known, Lasting, Class)) -> KeyId {
        let volatile = lasting == Lasting::Volatile || self.is_volatile(parent);
        let id = self.fresh();
        if let Some(node) = self.nodes.get_mut(&parent) {
            node.children.insert(name, id, &class);
        }
        self.nodes.insert(id, Node { class, volatile, ..Node::new(name.to_owned(), Some(parent), known) });
        id
    }

    /// 一度も使っていない番号。
    pub(crate) const fn fresh(&mut self) -> KeyId {
        self.next = self.next.saturating_add(1);
        KeyId(self.next)
    }

    /// 揮発のキーか。
    pub(crate) fn is_volatile(&self, id: KeyId) -> bool {
        self.node(id).is_some_and(|node| node.volatile)
    }

    /// キーを時刻 `now` に書いたと覚える。
    pub(crate) fn touch(&mut self, id: KeyId, now: u64) {
        if let Some(node) = self.nodes.get_mut(&id) {
            node.written = Some(now);
        }
    }

    /// 子の無いキーを時刻 `now` に消す。
    pub(crate) fn remove(&mut self, id: KeyId, now: u64) {
        let Some(node) = self.nodes.remove(&id) else { return };
        let Some(parent) = node.parent else { return };
        if let Some(parent) = self.nodes.get_mut(&parent) {
            parent.children.forget(&node.name);
            parent.written = Some(now);
        }
    }
}

impl Node {
    /// 子も値も無いキー。
    fn new(name: Vec<u16>, parent: Option<KeyId>, known: Known) -> Self {
        Self { name, parent, class: Class::default(), known, volatile: false, children: Children::default(), values: Values::default(), absent: Vec::new(), missing: Vec::new(), written: None }
    }

    /// 名前の値 (大文字と小文字を区別しない)。
    pub(crate) fn named(&self, name: &[u16]) -> Option<&Value> {
        self.values.position(name).and_then(|index| self.values.get(index))
    }

    /// 名前の値が無いと答えてよいか (値の全てを知っているか、無いと測った名前)。
    ///
    /// # 契約
    /// - 後: 値の全てを知っているキーか、[`Node::absent`] に (大文字と小文字を区別せずに) ある名前なら `true` @test(sake::guests wincurver::the_default_host_matches_windows)
    pub(crate) fn known_absent(&self, name: &[u16]) -> bool {
        match self.known {
            Known::All | Known::Values => true,
            Known::Names | Known::Partial | Known::Listed(_) | Known::Installed => {
                let wanted = folded(name);
                self.absent.iter().any(|absent| folded(&units(absent)) == wanted)
            }
        }
    }
}
