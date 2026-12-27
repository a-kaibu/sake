//! 名前の変換の表の行と、借りる状態。

use super::Windowscodecs;
use super::info::{NAMES, SCHEMAS};
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_windowscodecs_core::shorts::{self, State};

/// 関数の表。
pub static APIS: [Api; 3] = [
    api!(Windowscodecs, "WICMapGuidToShortName", narrow pure(naming) shorts::map_guid_to_short_name),
    api!(Windowscodecs, "WICMapSchemaToName", narrow pure(naming) shorts::map_schema_to_name),
    api!(Windowscodecs, "WICMapShortNameToGuid", narrow pure(naming) shorts::map_short_name_to_guid),
];

/// 表の行が借りる状態。
fn naming<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    State { listed: &mut windowscodecs.listed, names: &NAMES, schemas: &SCHEMAS, guest: Guest::new(env, process) }
}
