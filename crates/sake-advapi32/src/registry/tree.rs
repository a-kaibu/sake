//! キーの木: キーと値の持ち方と、初めの形 (registry.rs の先頭の説明)。

use sake_save::Save;
use sake_ordered::BTreeMap;

use sake::win::handles::key::KeyId;

use super::windows;
use super::values::{REG_EXPAND_SZ, REG_MULTI_SZ, REG_SZ};

/// CI の Windows 実機の HKEY_CURRENT_USER\Software の下のキー (動かすたびに見えたものの和)。
const USER_VENDORS: [&str; 9] = ["appdatalow", "ChangeTracker", "Classes", "Google", "Microsoft", "Mozilla", "Policies", "RegisteredApplications", "Wow6432Node"];
/// CI の Windows 実機の HKEY_LOCAL_MACHINE\Software (32 ビットのプロセスから見たもの) の下のキー。
const MACHINE_VENDORS: [&str; 14] = ["Classes", "Clients", "dotnet", "Google", "Intel", "LLVM", "Microsoft", "NuGet", "ODBC", "Policies", "Python", "RegisteredApplications", "SNIA", "Xamarin"];

/// CI の Windows 実機の HKEY_LOCAL_MACHINE\Software\Microsoft\Direct3D (32 ビットのプロセスから見たもの) の子のキー。
const DIRECT3D_KEYS: [&str; 3] = ["Drivers", "DX6TextureEnumInclusionList", "MostRecentApplication"];

/// HKEY_CURRENT_USER のキーの番号。
const USER_ROOT: KeyId = KeyId(1);
/// HKEY_LOCAL_MACHINE のキーの番号。
const MACHINE_ROOT: KeyId = KeyId(2);
/// 64 ビットの見え方 (KEY_WOW64_64KEY) の HKEY_LOCAL_MACHINE のキーの番号。
const MACHINE_ROOT_64: KeyId = KeyId(3);

/// キーについて sake が知っていること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Known {
    /// 全て (ゲストが作ったキー)。
    #[save(1)]
    All,
    /// 値の全てと並び (Windows の持つキーで、値を測ったもの)。並べた子の他の子は知らない。読むだけで、書くと消すは扱わない。
    #[save(2)]
    Values,
    /// 子のキーの名前だけ: 並べた子 (中身は知らない) の他は無い。値と並びは知らない (Software)。
    #[save(3)]
    Names,
    /// 並べた子があることだけ。他の子・持つ値の他の値・並びは知らない (根と会社のキー)。
    #[save(4)]
    Partial,
    /// 入れたアプリの鍵の親 (Uninstall)。在るかも中身も入れたアプリで変わるので、このキー自身と他の子は知らない。Inno Setup の鍵
    /// (名前が `_is1` で終わる) は、ゲストが作った (並べた) 子の他は無い (guest/unins.golden)。
    #[save(5)]
    Installed,
}

/// 文字列の値の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum TextKind {
    /// REG_SZ
    #[save(1)]
    Plain,
    /// REG_EXPAND_SZ (読むときに展開しない)。
    #[save(2)]
    Expand,
    /// REG_MULTI_SZ (0 で区切った文字列の並び)。
    #[save(3)]
    Multi,
}

impl TextKind {
    /// 種類の番号。
    pub(super) const fn code(self) -> u32 {
        match self {
            TextKind::Plain => REG_SZ,
            TextKind::Expand => REG_EXPAND_SZ,
            TextKind::Multi => REG_MULTI_SZ,
        }
    }
}

/// 値の中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Data {
    /// REG_SZ・REG_EXPAND_SZ (種類と UTF-16 の単位、A 版で書いた長さのまま)。
    #[save(1)]
    Text(#[save(1)] TextKind, #[save(2)] Vec<u16>),
    /// REG_DWORD・REG_BINARY (種類とバイト)。
    #[save(2)]
    Bytes(#[save(1)] u32, #[save(2)] Vec<u8>),
}

/// 値。
#[derive(Clone, Debug, Save)]
pub(super) struct Value {
    /// 名前 (UTF-16 の単位。空は既定の値)。
    #[save(1)]
    pub(super) name: Vec<u16>,
    #[save(2)]
    pub(super) data: Data,
}

/// キー。
#[derive(Clone, Debug, Save)]
pub(super) struct Node {
    /// 名前 (UTF-16 の単位)。
    #[save(1)]
    pub(super) name: Vec<u16>,
    /// 親のキー (根は `None`)。
    #[save(2)]
    pub(super) parent: Option<KeyId>,
    #[save(3)]
    pub(super) known: Known,
    /// 子のキー (大文字にした名前から引く。並びもこの順)。
    #[save(4)]
    pub(super) children: BTreeMap<Vec<u16>, KeyId>,
    #[save(5)]
    pub(super) values: Vec<Value>,
    /// 値の全てを知らないキーの、無いと測った値の名前。
    #[save(6)]
    pub(super) absent: Vec<String>,
    /// 子の全てを知らないキーの、無いと測った子の名前。
    #[save(7)]
    pub(super) missing: Vec<String>,
    /// 最後に書いた時刻 (1601 年からの 100 ナノ秒)。Windows の持つキーの時刻は測っていないので無い。
    #[save(8, absent = None)]
    pub(super) written: Option<u64>,
}

/// 大文字と小文字を区別しない名前の比べ方 (大文字にした名前)。
///
/// # 契約
/// - 後: 各単位を測った大文字の表 ([`sake::host::fold_unit`]) で写した名前 @test(sake::guests regw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
pub(super) fn folded(name: &[u16]) -> Vec<u16> {
    name.iter().map(|unit| sake::host::fold_unit(*unit)).collect()
}

/// ASCII の決まった名前の UTF-16 の単位。
pub(super) fn units(name: &str) -> Vec<u16> {
    name.encode_utf16().collect()
}

/// 予め決まったキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Root {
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
pub(crate) struct Registry {
    #[save(1)]
    nodes: BTreeMap<KeyId, Node>,
    #[save(2)]
    next: u64,
}

impl Registry {
    /// 予め決まったキーの番号。Windows の持つキーをまだ作っていなければ作る。
    ///
    /// # 契約
    /// - 後: `root` のキーの番号。予め決まったキーは、Windows 実機で見えた Software の下のキーを持つ @test(sake::guests regopen::the_default_host_matches_windows) @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests wincurver::the_default_host_matches_windows)
    /// - 変える: self
    pub(super) fn root(&mut self, root: Root) -> KeyId {
        if self.nodes.is_empty() {
            self.next = MACHINE_ROOT_64.0;
            for (id, name, vendors) in [(USER_ROOT, "HKEY_CURRENT_USER", &USER_VENDORS[..]), (MACHINE_ROOT, "HKEY_LOCAL_MACHINE", &MACHINE_VENDORS[..])] {
                let software = self.add_root(id, name, Known::Names);
                for vendor in vendors {
                    let key = self.add(software, &units(vendor), Known::Partial);
                    if id == USER_ROOT && *vendor == "Microsoft" {
                        let windows = self.add(key, &units("Windows"), Known::Partial);
                        let current = self.add(windows, &units("CurrentVersion"), Known::Partial);
                        self.add(current, &units("Uninstall"), Known::Installed);
                    }
                    if id == MACHINE_ROOT && *vendor == "Microsoft" {
                        self.add_direct3d(key);
                        windows::add(self, key, &windows::VALUES_32);
                    }
                }
            }
            windows::add_system(self, MACHINE_ROOT);
            let software = self.add_root(MACHINE_ROOT_64, "HKEY_LOCAL_MACHINE", Known::Partial);
            let microsoft = self.add(software, &units("Microsoft"), Known::Partial);
            windows::add(self, microsoft, &windows::VALUES_64);
            windows::add_cryptography(self, microsoft);
            self.share(MACHINE_ROOT, MACHINE_ROOT_64, &units("SYSTEM"));
            if let Some(user) = self.node_mut(USER_ROOT) {
                user.missing = vec!["HARDWARE".to_owned()];
            }
            for machine in [MACHINE_ROOT, MACHINE_ROOT_64] {
                super::processor::add(self, machine);
            }
        }
        match root {
            Root::User => USER_ROOT,
            Root::Machine => MACHINE_ROOT,
            Root::Machine64 => MACHINE_ROOT_64,
        }
    }

    /// 予め決まったキー `id` と、その下の `software` だけを知っている Software を足す。
    fn add_root(&mut self, id: KeyId, name: &str, software: Known) -> KeyId {
        self.nodes.insert(id, Node { name: units(name), parent: None, known: Known::Partial, children: BTreeMap::new(), values: Vec::new(), absent: Vec::new(), missing: Vec::new(), written: None });
        self.add(id, &units("Software"), software)
    }

    /// `from` の子 `name` を `to` の下にも置く (二つの見え方で一つのキー)。
    ///
    /// # 契約
    /// - 前: `from` に子 `name` があり、`to` には無い @caller
    /// - 後: `to` の子 `name` は `from` の子と同じキー @test(sake::guests x64guid::the_default_host_matches_windows)
    /// - 変える: self.nodes
    fn share(&mut self, from: KeyId, to: KeyId, name: &[u16]) {
        let key = folded(name);
        let Some(id) = self.nodes.get(&from).and_then(|node| node.children.get(&key)).copied() else { return };
        if let Some(node) = self.nodes.get_mut(&to) {
            node.children.insert(key, id);
        }
    }

    /// HKEY_LOCAL_MACHINE\Software\Microsoft の `microsoft` の下に Direct3D を足す。値が無く、子のキーは三つ (guest/regopen.golden の d3d.*)。
    ///
    /// # 契約
    /// - 前: `microsoft` に Direct3D は無い @caller
    /// - 後: Direct3D と三つの子を足す @test(sake::guests regopen::the_default_host_matches_windows)
    /// - 変える: self.nodes, self.next
    fn add_direct3d(&mut self, microsoft: KeyId) {
        let direct3d = self.add(microsoft, &units("Direct3D"), Known::All);
        for child in DIRECT3D_KEYS {
            self.add(direct3d, &units(child), Known::Partial);
        }
    }

    /// 番号のキー。
    pub(super) fn node(&self, id: KeyId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    /// 番号のキー (書き換えられる形)。
    pub(super) fn node_mut(&mut self, id: KeyId) -> Option<&mut Node> {
        self.nodes.get_mut(&id)
    }

    /// 子のキーを足す (親が無ければ根のように親の無いキーになる)。
    #[flux_rs::spec(fn(&mut Self, KeyId, &[u16], Known) -> KeyId)]
    pub(super) fn add(&mut self, parent: KeyId, name: &[u16], known: Known) -> KeyId {
        self.next = self.next.saturating_add(1);
        let id = KeyId(self.next);
        self.nodes.insert(id, Node { name: name.to_owned(), parent: Some(parent), known, children: BTreeMap::new(), values: Vec::new(), absent: Vec::new(), missing: Vec::new(), written: None });
        if let Some(node) = self.nodes.get_mut(&parent) {
            node.children.insert(folded(name), id);
        }
        id
    }

    /// キーを時刻 `now` に書いたと覚える。
    pub(super) fn touch(&mut self, id: KeyId, now: u64) {
        if let Some(node) = self.nodes.get_mut(&id) {
            node.written = Some(now);
        }
    }

    /// 子の無いキーを時刻 `now` に消す。
    pub(super) fn remove(&mut self, id: KeyId, now: u64) {
        let Some(node) = self.nodes.remove(&id) else { return };
        let Some(parent) = node.parent else { return };
        if let Some(parent) = self.nodes.get_mut(&parent) {
            parent.children.remove(&folded(&node.name));
            parent.written = Some(now);
        }
    }
}

impl Node {
    /// 名前の値の添字 (大文字と小文字を区別しない)。
    pub(super) fn value_index(&self, name: &[u16]) -> Option<usize> {
        let wanted = folded(name);
        self.values.iter().position(|value| folded(&value.name) == wanted)
    }

    /// 名前の値 (大文字と小文字を区別しない)。
    pub(super) fn named(&self, name: &[u16]) -> Option<&Value> {
        self.value_index(name).and_then(|index| self.values.get(index))
    }

    /// 名前の値が無いと答えてよいか (値の全てを知っているか、無いと測った名前)。
    ///
    /// # 契約
    /// - 後: 値の全てを知っているキーか、[`Node::absent`] に (大文字と小文字を区別せずに) ある名前なら `true` @test(sake::guests wincurver::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
    pub(super) fn known_absent(&self, name: &[u16]) -> bool {
        match self.known {
            Known::All | Known::Values => true,
            Known::Names | Known::Partial | Known::Installed => {
                let wanted = folded(name);
                self.absent.iter().any(|absent| folded(&units(absent)) == wanted)
            }
        }
    }
}
