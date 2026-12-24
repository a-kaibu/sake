//! 表の DLL の序数での引き方 (`GetProcAddress` に序数を渡したとき)。

use crate::pe::Symbol;
use crate::win::api::{Api, Dll};
use crate::win::leaf::Leaves;
use crate::win::exports::{Exported, by_ordinal};

use super::Lookup;

/// 表の DLL `stem` の記号。名前のある序数は、同じ入口のその名前にする (名前と序数で同じアドレスになる)。
///
/// # 契約
/// - 後: Windows の export で名前のある序数ならその名前、他はそのまま @test(sake::guests xinput::the_default_host_matches_windows)
pub(super) fn named_ordinal(stem: &str, symbol: Symbol) -> Symbol {
    match symbol {
        Symbol::Ordinal(ordinal) => match by_ordinal(stem, ordinal) {
            Some(Exported::Named(name)) => Symbol::Name(name.to_owned()),
            Some(Exported::Nameless | Exported::Absent) | None => Symbol::Ordinal(ordinal),
        },
        Symbol::Name(_) => symbol,
    }
}

/// 表の DLL `stem` の、名前の無い序数 `ordinal` を引く ([`named_ordinal`] の後)。
///
/// # 契約
/// - 後: 互換層の関数があれば `Api`、Windows に入口があるだけなら `Missing`、入口が無ければ `Absent`、序数を測っていない DLL は `Unmeasured` @test(sake::guests xinput::the_default_host_matches_windows)
///
/// 篩型で絞らない: 序数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(Leaves, &str, u16) -> Lookup<&Api>)]
pub(super) fn nameless_symbol(leaves: Leaves, stem: &str, ordinal: u16) -> Lookup<&'static Api> {
    let spec = Dll::named(stem).and_then(|dll| leaves.find_symbol(dll, &Symbol::Ordinal(ordinal)));
    if let Some(spec) = spec {
        return Lookup::Api(spec);
    }
    match by_ordinal(stem, ordinal) {
        Some(Exported::Named(_) | Exported::Nameless) => Lookup::Missing,
        Some(Exported::Absent) => Lookup::Absent,
        None => Lookup::Unmeasured,
    }
}
