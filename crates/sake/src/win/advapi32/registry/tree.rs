//! キーの木: キーと値の持ち方と、初めの形 (registry.rs の先頭の説明)。

use std::collections::BTreeMap;

use super::windows;
use super::{REG_EXPAND_SZ, REG_SZ};

/// CI の Windows 実機の HKEY_CURRENT_USER\Software の下のキー (動かすたびに見えたものの和)。
pub(super) const USER_VENDORS: [&str; 9] = ["appdatalow", "ChangeTracker", "Classes", "Google", "Microsoft", "Mozilla", "Policies", "RegisteredApplications", "Wow6432Node"];
/// CI の Windows 実機の HKEY_LOCAL_MACHINE\Software (32 ビットのプロセスから見たもの) の下のキー。
pub(super) const MACHINE_VENDORS: [&str; 14] = ["Classes", "Clients", "dotnet", "Google", "Intel", "LLVM", "Microsoft", "NuGet", "ODBC", "Policies", "Python", "RegisteredApplications", "SNIA", "Xamarin"];

/// CI の Windows 実機の HKEY_LOCAL_MACHINE\Software\Microsoft\Direct3D (32 ビットのプロセスから見たもの) の子のキー。
pub(super) const DIRECT3D_KEYS: [&str; 3] = ["Drivers", "DX6TextureEnumInclusionList", "MostRecentApplication"];

/// キーの番号 (ハンドルから引く。消したキーの番号は二度と使わない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct KeyId(u64);

/// HKEY_CURRENT_USER のキーの番号。
pub(super) const USER_ROOT: KeyId = KeyId(1);
/// HKEY_LOCAL_MACHINE のキーの番号。
pub(super) const MACHINE_ROOT: KeyId = KeyId(2);
/// 64 ビットの見え方 (KEY_WOW64_64KEY) の HKEY_LOCAL_MACHINE のキーの番号。
pub(super) const MACHINE_ROOT_64: KeyId = KeyId(3);

/// キーについて sake が知っていること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Known {
    /// 全て (ゲストが作ったキー)。
    All,
    /// 値の全てと並び (Windows の持つキーで、値を測ったもの)。並べた子の他の子は知らない。読むだけで、書くと消すは扱わない。
    Values,
    /// 子のキーの名前だけ: 並べた子 (中身は知らない) の他は無い。値と並びは知らない (Software)。
    Names,
    /// 並べた子があることだけ。他の子・持つ値の他の値・並びは知らない (根と会社のキー)。
    Partial,
    /// 入れたアプリの鍵の親 (Uninstall)。在るかも中身も入れたアプリで変わるので、このキー自身と他の子は知らない。Inno Setup の鍵
    /// (名前が `_is1` で終わる) は、ゲストが作った (並べた) 子の他は無い (guest/unins.golden)。
    Installed,
}

/// 文字列の値の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TextKind {
    /// REG_SZ
    Plain,
    /// REG_EXPAND_SZ (読むときに展開しない)。
    Expand,
}

impl TextKind {
    /// 種類の番号。
    ///
    /// # 契約
    /// - 後: REG_SZ か REG_EXPAND_SZ
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番号は決まった二つだけ
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn code(self) -> u32 {
        match self {
            TextKind::Plain => REG_SZ,
            TextKind::Expand => REG_EXPAND_SZ,
        }
    }
}

/// 値の中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Data {
    /// REG_SZ・REG_EXPAND_SZ (種類と UTF-16 の単位、A 版で書いた長さのまま)。
    Text(TextKind, Vec<u16>),
    /// REG_DWORD・REG_BINARY (種類とバイト)。
    Bytes(u32, Vec<u8>),
}

/// 値。
#[derive(Clone, Debug)]
pub(super) struct Value {
    /// 名前 (空は既定の値)。
    pub(super) name: String,
    pub(super) data: Data,
}

/// キー。
#[derive(Clone, Debug)]
pub(super) struct Node {
    pub(super) name: String,
    /// 親のキー (根は `None`)。
    pub(super) parent: Option<KeyId>,
    pub(super) known: Known,
    /// 子のキー (大文字にした名前から引く。並びもこの順)。
    pub(super) children: BTreeMap<String, KeyId>,
    pub(super) values: Vec<Value>,
    /// 値の全てを知らないキーの、無いと測った値の名前。
    pub(super) absent: &'static [&'static str],
}

/// 大文字と小文字を区別しない名前の比べ方 (大文字にした名前)。
///
/// # 契約
/// - 前: `name` は ASCII @caller
/// - 後: ASCII の大文字にした名前
pub(super) fn folded(name: &str) -> String {
    name.to_ascii_uppercase()
}

/// プロセスのレジストリ (キーの番号から引くキーの集まり)。
#[derive(Debug, Default)]
pub(in crate::win) struct Registry {
    nodes: BTreeMap<KeyId, Node>,
    next: u64,
}

impl Registry {
    /// 初めて使うときに、測った初めの木を作る (使わないゲストの起動は木の確保をしない)。
    ///
    /// # 契約
    /// - 後: 木が空なら初めの形のキーと値を作り、あれば何もしない @test(sake::guests regopen::the_default_host_matches_windows)
    /// - 変える: self
    pub(super) fn prepare(&mut self) {
        if !self.nodes.is_empty() {
            return;
        }
        self.next = MACHINE_ROOT_64.0;
        for (root, name, vendors) in [(USER_ROOT, "HKEY_CURRENT_USER", &USER_VENDORS[..]), (MACHINE_ROOT, "HKEY_LOCAL_MACHINE", &MACHINE_VENDORS[..])] {
            self.nodes.insert(root, Node { name: name.to_owned(), parent: None, known: Known::Partial, children: BTreeMap::new(), values: Vec::new(), absent: &[] });
            let software = self.add(root, "Software", Known::Names);
            for vendor in vendors {
                let id = self.add(software, vendor, Known::Partial);
                if root == USER_ROOT && *vendor == "Microsoft" {
                    let windows = self.add(id, "Windows", Known::Partial);
                    let current = self.add(windows, "CurrentVersion", Known::Partial);
                    self.add(current, "Uninstall", Known::Installed);
                }
                if root == MACHINE_ROOT && *vendor == "Microsoft" {
                    // HKEY_LOCAL_MACHINE\Software\Microsoft\Direct3D は値が無く、子のキーは三つ (guest/regopen.golden の d3d.*)。
                    let direct3d = self.add(id, "Direct3D", Known::All);
                    for child in DIRECT3D_KEYS {
                        self.add(direct3d, child, Known::Partial);
                    }
                    windows::add(self, id, &windows::VALUES_32);
                }
            }
        }
        self.nodes.insert(MACHINE_ROOT_64, Node { name: "HKEY_LOCAL_MACHINE".to_owned(), parent: None, known: Known::Partial, children: BTreeMap::new(), values: Vec::new(), absent: &[] });
        let software = self.add(MACHINE_ROOT_64, "Software", Known::Partial);
        let microsoft = self.add(software, "Microsoft", Known::Partial);
        windows::add(self, microsoft, &windows::VALUES_64);
    }

    /// 番号のキー。
    ///
    /// # 契約
    /// - 拒む: 無い (消した) 番号なら `None`
    /// - 後: 番号のキー
    pub(super) fn node(&self, id: KeyId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    /// 番号のキー (書き換えられる形)。
    ///
    /// # 契約
    /// - 拒む: 無い (消した) 番号なら `None`
    /// - 後: 番号のキーを書き換えられる形で返す (自らは変えない)
    /// - 変える: self.nodes
    /// - 失敗: 何も変えない
    pub(super) fn node_mut(&mut self, id: KeyId) -> Option<&mut Node> {
        self.nodes.get_mut(&id)
    }

    /// 子のキーを足す (親が無ければ根のように親の無いキーになる)。
    ///
    /// # 契約
    /// - 前: `parent` に `name` の子は無い @caller
    /// - 後: 新しい番号の、何も持たない子のキーの番号
    /// - 変える: self.nodes, self.next
    pub(super) fn add(&mut self, parent: KeyId, name: &str, known: Known) -> KeyId {
        self.next = self.next.saturating_add(1);
        let id = KeyId(self.next);
        self.nodes.insert(id, Node { name: name.to_owned(), parent: Some(parent), known, children: BTreeMap::new(), values: Vec::new(), absent: &[] });
        if let Some(node) = self.nodes.get_mut(&parent) {
            node.children.insert(folded(name), id);
        }
        id
    }

    /// 子の無いキーを消す。
    ///
    /// # 契約
    /// - 前: `id` は子の無い、根でないキー @caller
    /// - 後: キーと親からの繋がりを消す
    /// - 変える: self.nodes
    pub(super) fn remove(&mut self, id: KeyId) {
        let Some(node) = self.nodes.remove(&id) else { return };
        let Some(parent) = node.parent else { return };
        if let Some(parent) = self.nodes.get_mut(&parent) {
            parent.children.remove(&folded(&node.name));
        }
    }
}

impl Node {
    /// 名前の値の添字 (大文字と小文字を区別しない)。
    ///
    /// # 契約
    /// - 拒む: 一致する値が無ければ `None`
    /// - 後: 一致する値の添字
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, &str) -> Option<usize>)]
    pub(super) fn value_index(&self, name: &str) -> Option<usize> {
        let wanted = folded(name);
        self.values.iter().position(|value| folded(&value.name) == wanted)
    }

    /// 名前の値 (大文字と小文字を区別しない)。
    ///
    /// # 契約
    /// - 拒む: 一致する値が無ければ `None`
    /// - 後: 一致する値
    pub(super) fn named(&self, name: &str) -> Option<&Value> {
        self.value_index(name).and_then(|index| self.values.get(index))
    }
}
