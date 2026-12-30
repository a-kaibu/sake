//! cabinet の FDI (書庫の展開) の関数の表と、状態を借りる所。処理は [`sake_cabinet_core::fdi`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_cabinet_core::fdi::{Cabinets, Copy, Create, Destroy, IsCabinet, Unpacker};
use sake_save::Save;

/// cabinet の状態。
#[derive(Debug, Default, Save)]
pub struct Cabinet {
    /// 開いた HFDI と置き場。
    cabinets: Cabinets,
}

sake::win::leaf::leaf!(Cabinet, Cabinet);

impl sake::win::ctx::SetsLastError for Cabinet {}

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// FDI の関数。
pub static APIS: [Api; 4] = [
    api!(Cabinet, "FDICreate", cdecl portable step(unpacker) Create),
    api!(Cabinet, "FDIIsCabinet", cdecl portable step(unpacker) IsCabinet),
    api!(Cabinet, "FDIDestroy", cdecl portable step(unpacker) Destroy),
    api!(Cabinet, "FDICopy", cdecl portable step(unpacker) Copy),
];

/// FDI の関数が借りる状態。
fn unpacker<'a>(ctx: &'a mut Ctx<'_, '_, Cabinet>) -> Unpacker<'a> {
    let process = ctx.process();
    let (cabinet, _, env) = ctx.parts();
    Unpacker { cabinets: &mut cabinet.cabinets, guest: Guest::new(env, process) }
}
