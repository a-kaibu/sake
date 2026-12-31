//! 実行に入れた葉の DLL の一覧と、表の行・インターフェイスの引き方と保存。

use sake_num::{Absent, OrAbsent as _};
use sake_save::{Input, LoadError, Save, Writer};

use super::{Class, Hooks, Leaf};
use crate::pe::Symbol;
use crate::win::api::{Api, Dll, ORDINALS, Widths};
use crate::win::exports::{Exported, by_ordinal};
use crate::win::ole32::com::{Interface, Slot};
use crate::win::win16::Steps16;

/// 実行に入れた葉の DLL の一覧。
#[derive(Clone, Copy, Debug)]
pub struct Shelf(&'static [&'static Leaf], Option<Steps16>);

impl Shelf {
    /// 葉の DLL を一つも入れない一覧 (本体の DLL だけ)。
    pub const BASE: Shelf = Shelf(&[], None);

    /// 葉の DLL `leaves` と、16 ビットのプログラムの関数 `sixteen` の一覧。
    #[must_use]
    pub const fn new(leaves: &'static [&'static Leaf], sixteen: Steps16) -> Shelf {
        Shelf(leaves, Some(sixteen))
    }

    /// 16 ビットのプログラムの関数。
    pub(in crate::win) const fn sixteen(self) -> Option<Steps16> {
        self.1
    }

    /// 葉の DLL `dll`。
    pub(in crate::win) fn get(self, dll: Dll) -> Option<&'static Leaf> {
        self.0.iter().copied().find(|leaf| leaf.dll == dll)
    }

    /// 葉の DLL の、本体の出来事を受ける関数。
    pub(in crate::win) fn hooks(self) -> impl Iterator<Item = &'static Hooks> {
        self.0.iter().map(|leaf| &leaf.hooks)
    }

    /// CLSID `id` の、葉の DLL がサーバのクラス。
    ///
    /// # 契約
    /// - 拒む: どの葉の DLL のクラスでもなければ `None`
    /// - 後: `id` を [`Class::ids`] に持つクラス @test(sake::guests comdsound::the_default_host_matches_windows) @test(sake::guests wicfactory::the_default_host_matches_windows)
    #[must_use]
    pub fn class(self, id: &[u8; 16]) -> Option<&'static Class> {
        self.0.iter().flat_map(|leaf| leaf.classes).find(|class| class.ids.contains(id))
    }

    /// `dll` の関数の表。土台の表と、`dll` の葉の全ての表。実行に入れていない葉の DLL なら葉の表は無い。
    fn tables(self, dll: Dll) -> smallvec::SmallVec<[&'static [&'static [Api]]; 8]> {
        let mut all = smallvec::SmallVec::new();
        all.push(dll.within().absent(Absent::Declined, &[]));
        for leaf in self.0 {
            if leaf.dll == dll {
                all.push(leaf.tables);
            }
        }
        all
    }

    /// `dll` の関数の全て。土台の表と、葉の表の両方。実行に入れていない葉の DLL なら空。
    #[must_use]
    pub fn apis(self, dll: Dll) -> Vec<&'static Api> {
        let mut all = Vec::new();
        for tables in self.tables(dll) {
            for table in tables {
                all.extend(table.iter());
            }
        }
        all
    }

    /// `dll` のインターフェイスの全て。実行に入れていない葉の DLL なら空。
    #[must_use]
    pub fn interfaces(self, dll: Dll) -> &'static [&'static Interface] {
        self.get(dll).map(|leaf| leaf.interfaces).absent(Absent::NotFound, &[])
    }

    /// `dll` の、名前 `name` のインターフェイス。
    ///
    /// # 契約
    /// - 拒む: `dll` の一覧に無ければ `None`
    /// - 後: `dll` の一覧にある、その名前のインターフェイス @test(every_interface_is_found_where_the_lists_put_it)
    #[must_use]
    pub fn interface(self, dll: Dll, name: &str) -> Option<&'static Interface> {
        self.interfaces(dll).iter().copied().find(|interface| interface.name == name)
    }

    /// `dll` の表の、名前 `name` の行。どの幅の関数の行も引く (保存した行を読み戻すのに使う)。
    ///
    /// # 契約
    /// - 拒む: `dll` の表に無ければ `None`
    /// - 後: `dll` の表にある、その名前の行 @test(every_api_is_found_where_the_tables_put_it)
    #[must_use]
    pub fn row(self, dll: Dll, name: &str) -> Option<&'static Api> {
        for tables in self.tables(dll) {
            for table in tables {
                if let Some(found) = table.iter().find(|spec| spec.name == name) {
                    return Some(found);
                }
            }
        }
        None
    }

    /// `dll` のインターフェイスの方法の、名前 `name` の行。止まった方法の続きの保存を読み戻すのに使う。
    ///
    /// # 契約
    /// - 拒む: どのインターフェイスにも無ければ `None`
    /// - 後: その名前の方法の行 @test(every_api_and_interface_comes_back_from_a_save)
    #[must_use]
    pub fn method(self, dll: Dll, name: &str) -> Option<&'static Api> {
        self.interfaces(dll).iter().flat_map(|interface| interface.slots).find_map(|slot| match slot {
            Slot::Api(api) if api.name == name => Some(api),
            Slot::Api(_) | Slot::Missing(_) => None,
        })
    }

    /// 32 ビットのプログラムが引く、`dll` の名前 `name` の関数。
    ///
    /// # 契約
    /// - 拒む: `dll` の表に無いか、x64 の DLL だけの関数なら `None`
    /// - 後: `dll` の表にある、その名前の関数 @test(every_api_is_found_where_the_tables_put_it)
    #[must_use]
    pub fn find(self, dll: Dll, name: &str) -> Option<&'static Api> {
        self.row(dll, name).filter(|api| api.widths != Widths::Wide)
    }

    /// x64 のプログラムが直に呼べる、`dll` の名前 `name` の関数。
    ///
    /// # 契約
    /// - 拒む: `dll` の表に無いか、幅を広げる表を通して呼ぶ関数なら `None`
    /// - 後: `dll` の表にある、その名前の関数 @test(every_api_is_found_where_the_tables_put_it)
    #[must_use]
    pub fn find_wide(self, dll: Dll, name: &str) -> Option<&'static Api> {
        self.row(dll, name).filter(|api| api.widths != Widths::Narrow)
    }

    /// 葉の DLL `dll` の export しない入口の全て。
    #[must_use]
    pub fn entries(self, dll: Dll) -> &'static [Api] {
        self.get(dll).map(|leaf| leaf.entries).absent(Absent::NotFound, &[])
    }

    /// 葉の DLL `dll` の、名前 `name` の export しない入口。ゲストが名前で引く [`Shelf::find`] からは見えない。
    ///
    /// # 契約
    /// - 拒む: `dll` の入口に無ければ `None`
    /// - 後: `dll` の、その名前の入口 @test(entries_are_not_exports)
    #[must_use]
    pub fn entry(self, dll: Dll, name: &str) -> Option<&'static Api> {
        self.entries(dll).iter().find(|spec| spec.name == name)
    }

    /// `dll` の、import の記号の関数。
    ///
    /// # 契約
    /// - 後: 名前なら表のその名前の関数、序数なら Windows の export のその序数の名前 (名前の無い序数は [`ORDINALS`] の名前) の関数。無ければ `None` @test(every_ordinal_names_an_api) @test(sake::guests olepicture::the_default_host_matches_windows)
    #[must_use]
    pub fn find_symbol(self, dll: Dll, symbol: &Symbol) -> Option<&'static Api> {
        let ordinal = match symbol {
            Symbol::Name(name) => return self.find(dll, name),
            Symbol::Ordinal(ordinal) => *ordinal,
        };
        if let Some(Exported::Named(name)) = by_ordinal(dll.name(), ordinal) {
            return self.find(dll, name);
        }
        let (_, _, name) = ORDINALS.iter().find(|(owner, number, _)| *owner == dll && *number == ordinal)?;
        self.find(dll, name)
    }
}

/// 状態ではなく実行に入れるものなので、何も書かない。読む側が渡した一覧 ([`sake_save::read_with`]) になる。
impl Save for Shelf {
    fn save(&self, _: &mut Writer) {}

    fn load(input: Input<'_>) -> Result<Shelf, LoadError> {
        <()>::load(input)?;
        input.tables::<Shelf>().copied()
    }
}

/// DLL と名前で書く (export しない入口も)。読む側の一覧に無い関数は読めない。
impl Save for &'static Api {
    fn save(&self, out: &mut Writer) {
        (self.module, String::from(self.name)).save(out);
    }

    fn load(input: Input<'_>) -> Result<&'static Api, LoadError> {
        let (dll, name) = <(Dll, String)>::load(input)?;
        let shelf = input.tables::<Shelf>()?;
        shelf.row(dll, &name).or_else(|| shelf.entry(dll, &name)).or_else(|| shelf.method(dll, &name)).ok_or(LoadError::Malformed)
    }
}

/// DLL と名前で書く。
impl Save for &'static Interface {
    fn save(&self, out: &mut Writer) {
        (self.module, String::from(self.name)).save(out);
    }

    fn load(input: Input<'_>) -> Result<&'static Interface, LoadError> {
        let (dll, name) = <(Dll, String)>::load(input)?;
        input.tables::<Shelf>()?.interface(dll, &name).ok_or(LoadError::Malformed)
    }
}
