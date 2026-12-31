//! 参照の数と、版ごとのインターフェイスと、本体の終わり。
//!
//! 実機は、版ごとのインターフェイスの参照を別々に数え、どの版の参照も尽きたときに本体を消す (guest/ddrefs.golden・guest/ddfaces.golden)。
//! 作ったものは、作った DirectDraw のインターフェイスの参照を持つ。持つ数は版と物で違う ([`super::faces::DrawVersion::held`]・guest/ddshare.golden)。

mod face;
pub(super) use face::{new_object, core_of};

use sake_ddraw_core::release::Free;
use super::{Kind, Object};
use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::ole32::com::Interface;

/// 表から外したものを順に返す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, Vec<Free>) -> Result<(), End>)]
pub(super) fn free(ctx: &mut Ctx<'_, '_, Ddraw>, freed: Vec<Free>) -> Result<(), End> {
    for gone in freed {
        match gone {
            Free::Object(at) => ctx.free_com_object(at)?,
            Free::Pages(at) => ctx.free_pages(Va::new(at))?,
            Free::ScreenDc(dc) => super::needs::drop_screen_dc(ctx, sake_gdi32::Hgdi(dc)),
        }
    }
    Ok(())
}
