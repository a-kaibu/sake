//! 文字列からクラスの GUID を引く関数の表の行と、覚えを借りる所。処理は [`sake_ole32_core::guid::classes`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::ole32::Ole32;
use sake::win::step::Guest;
use sake_ole32_core::guid::classes::{Classes, clsid_from_prog_id, clsid_from_string};

/// 文字列からクラスを引く関数。
pub static APIS: [Api; 2] = [
    api!(Ole32, "CLSIDFromProgID", pure(classes) clsid_from_prog_id),
    api!(Ole32, "CLSIDFromString", pure(classes) clsid_from_string),
];

/// クラスを引く関数が借りる状態。
fn classes<'a>(ctx: &'a mut Ctx<'_, '_, Ole32>) -> Classes<'a> {
    let process = ctx.process();
    let (ole32, _, env) = ctx.neighbours();
    Classes { guest: Guest::new(env, process), opened: &mut ole32.classes_opened, found: &mut ole32.prog_id_found, missed: &mut ole32.prog_id_missed }
}
