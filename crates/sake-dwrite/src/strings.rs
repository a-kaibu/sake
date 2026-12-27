//! 地域ごとの文字列の方法に貸すもの。方法は [`sake_dwrite_core::strings`]。

use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake_dwrite_core::strings::{Strings, Table, Texts};
use sake::win::step::Guest;

use super::Dwrite;
use super::object::Kind;

impl Table for Dwrite {
    fn texts(&self, ComObject(this): ComObject) -> Option<&Texts> {
        if let Kind::Strings(texts) = self.objects.kind_ref(this)? { Some(texts) } else { None }
    }
}

/// 文字列の方法に貸すオブジェクトの表と呼び出し元のメモリ。
pub(super) fn strings<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Strings<'a> {
    let process = ctx.process();
    let (dwrite, _, _, env) = ctx.layers();
    Strings { table: dwrite, guest: Guest::new(env, process) }
}
