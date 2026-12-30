//! 描画の設定のポインタの引き方。値と読む方法は [`sake_dwrite_core::rendering`]。

use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake_dwrite_core::rendering::{Rendering, Table};
pub(super) use sake_dwrite_core::rendering::{MACHINE, Modes, Params};

use super::Dwrite;
use super::object::Kind;

impl Table for Dwrite {
    fn params(&self, ComObject(this): ComObject) -> Option<Params> {
        if let Kind::Params(params) = self.objects.kind_ref(this)? { Some(*params) } else { None }
    }
}

/// 読む方法に貸すオブジェクトの表。
pub(super) fn rendering<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Rendering<'a> {
    Rendering(ctx.dll_mut())
}
