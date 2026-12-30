//! 面を面に付けること: 五つの版の AddAttachedSurface・DeleteAttachedSurface・GetAttachedSurface・EnumAttachedSurfaces (実機: guest/ddattach.golden)。
//!
//! 同じ種類の面 (どちらもテクスチャか、どちらもテクスチャでなく、深度も同じ) を付けると、二つの面は輪になる: 付けられた面も、付けた面を付いている面として返す。
//! 輪の最後のつなぎ ([`Link::counted`] が偽) だけは参照を持たない。

#[cfg(kani)]
mod proofs;
use sake::win::state;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, Param};
use sake::win::ctx::Ctx;
use super::api::*;
use super::desc::{Caps2, Layout};
use super::faces::SurfaceVersion;
use super::refs::{core_of, lend, surface_face, surface_version};
use super::search::{Walk, call_surface};
use super::{Chain, Ddraw};

/// 面 `this` に付いている面の本体。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: AddAttachedSurface で付けた面 (新しい順)、その後に、連鎖の次の面か、キューブマップのほかの面とミップマップの次の段 (作ったときの並び) @test(sake::guests ddrandom::the_default_host_matches_windows) @test(sake::guests ddattach::the_default_host_matches_windows) @test(sake::guests ddmips::the_default_host_matches_windows) @test(sake::guests ddowner::the_default_host_matches_windows)
fn attachments(ddraw: &Ddraw, api: &'static str, this: u32) -> Result<Vec<u32>, End> {
    let current = surface(ddraw, api, this)?;
    let chain = match &current.chain {
        Chain::None => Vec::new(),
        Chain::Front { next, backs: _ } | Chain::Back { next } => vec![*next],
        Chain::Whole { parts } | Chain::Part { parts } => parts.clone(),
    };
    let mut attached: Vec<u32> = current.links.all().iter().map(|link| core_of(ddraw, link.to)).collect();
    attached.extend(chain);
    Ok(attached)
}


/// 面 `this` に付いている面のうち、求めた性質 `asked` の初めの面。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: [`attachments`] の順で、[`Caps2::answers`] の初めの面。無ければ `None` @test(sake::guests ddrefs::the_default_host_matches_windows)
fn answering(ddraw: &Ddraw, api: &'static str, this: u32, asked: Caps2) -> Result<Option<u32>, End> {
    for at in attachments(ddraw, api, this)? {
        if surface(ddraw, api, at)?.caps.answers(asked) {
            return Ok(Some(at));
        }
    }
    Ok(None)
}

/// # 契約
/// - 拒む: 面でない、読み書きできない引数なら `End`
/// - 後: [`attachments`] のうち、求めた性質の初めの面 ([`Caps2::answers`]) を、呼んだ版の
///   [`super::faces::SurfaceVersion::attached`] の番地で、参照を増やして書いて DD_OK。さもなければ 0 を書いて DDERR_NOTFOUND @test(sake::guests ddrefs::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_attached_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, caps, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetAttachedSurface";
    let version = surface_version(ctx.dll(), API, this.0)?.attached();
    // 実機: 三つ目までの版は DDSCAPS を渡し、IDirectDrawSurface4 は DDSCAPS2 を渡すが最初の語だけを比べる。
    let asked = match surface_version(ctx.dll(), API, this.0)? {
        SurfaceVersion::Seventh => Caps2::read(&read_in(ctx, API, caps.get(), Caps2::LEN)?).ok_or(state("構造体の長さ"))?,
        SurfaceVersion::First | SurfaceVersion::Second | SurfaceVersion::Third | SurfaceVersion::Fourth => Caps2 { caps: read_word(ctx, API, caps.get())?, ..Caps2::default() },
    };
    let Some(found) = answering(ctx.dll(), API, this.0, asked)? else {
        write_out(ctx, API, out.get(), &0u32.to_le_bytes())?;
        return Ok(Reply::Return(DDERR_NOTFOUND));
    };
    let face = surface_face(ctx, API, found, version)?;
    lend(ctx, API, out.get(), face)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 呼び返しが NULL なら E_INVALIDARG。[`attachments`] の面を順に、呼んだ版の [`super::faces::SurfaceVersion::attached`] の番地に参照を一つ足して呼び返す @test(sake::guests ddsurfq::the_default_host_matches_windows) @test(sake::guests ddowner::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Param, Va)) -> Result<Reply, End>)]
pub(super) fn enum_attached_surfaces(ctx: &mut Ctx<'_, '_, Ddraw>, (this, context, target): (ComObject, Param, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::EnumAttachedSurfaces";
    let version = surface_version(ctx.dll(), API, this.0)?.attached();
    if target.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let attached = attachments(ctx.dll(), API, this.0)?;
    let walk = Walk::new(ctx.dll(), target.get(), context.0, version, &attached)?;
    call_surface(ctx, walk)
}
