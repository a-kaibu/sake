//! 描画の設定のポインタを引く。値と読む方法は [`sake_dwrite_core::rendering`]。

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake_dwrite_core::rendering::{Rendering, Table};
pub(super) use sake_dwrite_core::rendering::{MACHINE, Modes, Params};

use super::Dwrite;
use super::cases::DwriteCase;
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

/// ポインタ `this` の描画の設定。
///
/// # 契約
/// - 拒む: 描画の設定のポインタでなければ `End`
/// - 後: 作ったときの値 @test(sake::guests dwparams::the_default_host_matches_windows)
pub(super) fn params(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: ComObject) -> Result<Params, End> {
    rendering(ctx).0.params(this).ok_or(unsupported(api, DwriteCase::NotObject))
}
