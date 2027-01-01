//! レジストリの関数 (`RegOpenKeyEx`・`RegQueryValueEx`・`RegEnumKeyEx` と、その仲間)。木も処理も [`sake_registry_core`]。

use sake::win::api::{Api, api};
use sake::win::calls::TIME_STAMP_HZ;
use sake::win::ctx::Ctx;
use sake::win::step::{Guest, Halt};
use sake_cpu::exec::cpuid;
use sake_registry_core::create::{reg_create_key, reg_create_key_ex};
use sake_registry_core::delete::{reg_delete_key, reg_delete_key_ex, reg_delete_tree};
use sake_registry_core::get::{Expanding, reg_get_value};
use sake_registry_core::info::{reg_query_info_key, reg_query_value_a, reg_set_value_a};
use sake_registry_core::keys::{Ansi, Keys, Wide, reg_close_key, reg_flush_key};
use sake_registry_core::listing::{reg_enum_key, reg_enum_key_ex, reg_enum_value};
use sake_registry_core::machine::Processor;
use sake_registry_core::open::{reg_open_key, reg_open_key_ex};
use sake_registry_core::pending::postpone_rename;
use sake_registry_core::values::{reg_delete_value, reg_query_value_ex, reg_set_value_ex};

use crate::Advapi32;

/// レジストリの関数。
pub static APIS: [Api; 34] = [
    api!(Advapi32, "RegOpenKeyA", pure(keys) reg_open_key::<Ansi>),
    api!(Advapi32, "RegOpenKeyW", pure(keys) reg_open_key::<Wide>),
    api!(Advapi32, "RegOpenKeyExA", pure(keys) reg_open_key_ex::<Ansi>),
    api!(Advapi32, "RegOpenKeyExW", pure(keys) reg_open_key_ex::<Wide>),
    api!(Advapi32, "RegCreateKeyExA", pure(keys) reg_create_key_ex::<Ansi>),
    api!(Advapi32, "RegCreateKeyExW", pure(keys) reg_create_key_ex::<Wide>),
    api!(Advapi32, "RegCreateKeyA", pure(keys) reg_create_key::<Ansi>),
    api!(Advapi32, "RegCreateKeyW", pure(keys) reg_create_key::<Wide>),
    api!(Advapi32, "RegCloseKey", pure(keys) reg_close_key),
    api!(Advapi32, "RegFlushKey", pure(keys) reg_flush_key),
    api!(Advapi32, "RegDeleteKeyA", pure(keys) reg_delete_key::<Ansi>),
    api!(Advapi32, "RegDeleteKeyW", pure(keys) reg_delete_key::<Wide>),
    api!(Advapi32, "RegDeleteKeyExA", pure(keys) reg_delete_key_ex::<Ansi>),
    api!(Advapi32, "RegDeleteKeyExW", pure(keys) reg_delete_key_ex::<Wide>),
    api!(Advapi32, "RegDeleteTreeA", pure(keys) reg_delete_tree::<Ansi>),
    api!(Advapi32, "RegDeleteTreeW", pure(keys) reg_delete_tree::<Wide>),
    api!(Advapi32, "RegQueryValueExA", pure(keys) reg_query_value_ex::<Ansi>),
    api!(Advapi32, "RegQueryValueExW", pure(keys) reg_query_value_ex::<Wide>),
    api!(Advapi32, "RegSetValueExA", pure(keys) reg_set_value_ex::<Ansi>),
    api!(Advapi32, "RegSetValueExW", pure(keys) reg_set_value_ex::<Wide>),
    api!(Advapi32, "RegDeleteValueA", pure(keys) reg_delete_value::<Ansi>),
    api!(Advapi32, "RegDeleteValueW", pure(keys) reg_delete_value::<Wide>),
    api!(Advapi32, "RegGetValueA", pure(Expandable) reg_get_value::<Ansi, Expandable<'_, '_, '_>>),
    api!(Advapi32, "RegGetValueW", pure(Expandable) reg_get_value::<Wide, Expandable<'_, '_, '_>>),
    api!(Advapi32, "RegQueryInfoKeyA", pure(keys) reg_query_info_key::<Ansi>),
    api!(Advapi32, "RegQueryInfoKeyW", pure(keys) reg_query_info_key::<Wide>),
    api!(Advapi32, "RegQueryValueA", pure(keys) reg_query_value_a),
    api!(Advapi32, "RegSetValueA", pure(keys) reg_set_value_a),
    api!(Advapi32, "RegEnumKeyA", pure(keys) reg_enum_key::<Ansi>),
    api!(Advapi32, "RegEnumKeyW", pure(keys) reg_enum_key::<Wide>),
    api!(Advapi32, "RegEnumKeyExA", pure(keys) reg_enum_key_ex::<Ansi>),
    api!(Advapi32, "RegEnumKeyExW", pure(keys) reg_enum_key_ex::<Wide>),
    api!(Advapi32, "RegEnumValueA", pure(keys) reg_enum_value::<Ansi>),
    api!(Advapi32, "RegEnumValueW", pure(keys) reg_enum_value::<Wide>),
];

/// kernel32 の `MoveFileEx` のための、export しない入口。
pub(crate) const PENDING_ENTRY: Api = api!(Advapi32, "PostponeRename", narrow pure(keys) postpone_rename);

/// レジストリに見せる CPU。
const PROCESSOR: Processor = {
    let [_, first, third, second] = cpuid::leaf(0);
    Processor { vendor: [first, second, third], name: cpuid::NAME, hertz: TIME_STAMP_HZ }
};

/// レジストリの関数が借りるもの。
fn keys<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> Keys<'a> {
    let process = ctx.process();
    let wide = ctx.view().is_wide();
    let now = ctx.env().host.wall().utc;
    let code_page = ctx.core().code_page;
    let (advapi, _, core, env) = ctx.layers();
    Keys { guest: Guest::new(env, process), registry: &mut advapi.registry, handles: &mut core.handles, now, wide, processor: PROCESSOR, code_page }
}

/// 環境変数も引く関数が借りるもの。
struct Expandable<'a, 'w, 'e>(&'a mut Ctx<'w, 'e, Advapi32>);

impl Expanding for Expandable<'_, '_, '_> {
    fn keys(&mut self) -> Keys<'_> {
        keys(self.0)
    }

    fn expanded(&mut self, text: &[u16]) -> Result<Vec<u16>, Halt> {
        self.0.expand_environment(text)
    }
}
