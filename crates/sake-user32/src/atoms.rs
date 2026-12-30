//! user32 の表の番号を使う関数: RegisterWindowMessageA・W と RegisterClipboardFormatA・W。ウィンドウのプロパティは [`super::props`]。
//! 処理は [`sake_user32_core::atoms::calls`]。

use crate::User;
use sake::end::End;
use sake::win::api::{Api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_user32_core::atoms::calls::{self, ClassNames, Registry, Unregistered};

/// 登録したメッセージとクリップボードの形式。
pub static APIS: [Api; 4] = [
    row!(User32, "RegisterWindowMessageA", pure(view) calls::register_a, crate::frame::FirstUse::BOTH),
    row!(User32, "RegisterWindowMessageW", pure(view) calls::register_message_w, crate::frame::FirstUse::BOTH),
    row!(User32, "RegisterClipboardFormatA", pure(view) calls::register_a),
    row!(User32, "RegisterClipboardFormatW", pure(view) calls::register_format_w, crate::frame::FirstUse::SIZED),
];

impl ClassNames for crate::Local {
    fn class_named(&self, key: &[u8]) -> bool {
        self.classes.values().any(|class| *class.key == *key)
    }
}

/// 登録の関数の借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Registry<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    Registry { guest: Guest::new(env, process), atoms: &mut user.atoms, classes: &user.local }
}

/// 名前 `text` の、user32 の表の番号。
///
/// # 契約
/// - 拒む: [`calls::number`] の拒むもの。番号が尽きれば `Limit`
/// - 後: 大文字と小文字を区別しない同じ名前には同じ番号、新しい名前には user32 の表の新しい番号 @test(sake::translated guest::atoms::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&str, &mut Ctx<User>, Vec<u8>) -> Result<u32, End>)]
pub(super) fn message_number(api: &'static str, ctx: &mut Ctx<'_, '_, User>, text: Vec<u8>) -> Result<u32, End> {
    let user = ctx.dll_mut();
    match calls::number(&mut user.atoms, &user.local, text) {
        Ok(atom) => Ok(u32::from(atom)),
        Err(Unregistered::Refused(case)) => Err(unsupported(api, case)),
        Err(Unregistered::Spent) => Err(End::Limit(kome::Resource::HostMemory)),
    }
}
