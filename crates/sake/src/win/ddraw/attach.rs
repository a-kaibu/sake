//! 面を面に付けること: 五つの版の AddAttachedSurface・DeleteAttachedSurface・GetAttachedSurface・EnumAttachedSurfaces (実機: guest/ddattach.golden)。
//!
//! 同じ種類の面 (どちらもテクスチャか、どちらもテクスチャでなく、深度も同じ) を付けると、二つの面は輪になる: 付けられた面も、付けた面を付いている面として返す。
//! 輪の最後のつなぎ ([`Link::counted`] が偽) だけは参照を持たない。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::DdrawCase;
use crate::win::ctx::Ctx;
use super::api::*;
use super::desc::{Caps2, Layout};
use super::faces::SurfaceVersion;
use super::refs::{core_of, drop_ref, lend, retain, surface_face, surface_version};
use super::search::{Walk, call_surface};
use super::{Chain, DDSCAPS_TEXTURE, DDSCAPS_VIDEOMEMORY, DDSCAPS_ZBUFFER, Ddraw, Surface};

/// 付けた面との間柄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
    /// 同じ種類の面の輪の次の面。
    Ring,
    /// 違う種類の面に付いた深度の面。
    Depth,
    /// 違う種類の、深度でない面。
    Apart,
}

/// 付いている面へのつなぎ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Link {
    /// 付いている面のインターフェイス。
    pub(super) to: u32,
    /// 参照を持つか。
    pub(super) counted: bool,
    /// 間柄。
    pub(super) role: Role,
}

/// 面に付いている面。新しく付けた順。
#[derive(Debug, Default)]
pub(super) struct Links(Vec<Link>);

impl Links {
    /// 何も付いていない。
    ///
    /// # 契約
    /// - 後: 空の列
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn() -> Self)]
    pub(super) const fn new() -> Self {
        Self(Vec::new())
    }

    /// 全てのつなぎ。
    ///
    /// # 契約
    /// - 後: 新しく付けた順の列
    ///
    /// 篩型で絞らない: 列を貸すだけ
    #[flux_rs::spec(fn(&Self) -> &[Link])]
    pub(super) fn all(&self) -> &[Link] {
        &self.0
    }

    /// 間柄が `role` の、一番新しいつなぎ。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 間柄が `role` の初めのつなぎ
    ///
    /// 篩型で絞らない: 列を見るだけ
    #[flux_rs::spec(fn(&Self, Role) -> Option<Link>)]
    pub(super) fn latest(&self, role: Role) -> Option<Link> {
        for link in &self.0 {
            if link.role == role {
                return Some(*link);
            }
        }
        None
    }

    /// 参照を持つつなぎの面。
    ///
    /// # 契約
    /// - 後: 参照を持つつなぎの番地を、新しく付けた順に
    ///
    /// 篩型で絞らない: 列を見るだけ
    #[flux_rs::spec(fn(Self) -> Vec<u32>)]
    pub(super) fn into_counted(self) -> Vec<u32> {
        let mut held = Vec::new();
        for link in self.0 {
            if link.counted {
                held.push(link.to);
            }
        }
        held
    }

    /// 新しいつなぎを足す。
    ///
    /// # 契約
    /// - 後: `link` が初めのつなぎになる
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (置くだけ)
    #[flux_rs::spec(fn(&mut Self, Link))]
    fn join(&mut self, link: Link) {
        self.0.insert(0, link);
    }

    /// `to` へのつなぎを外す。
    ///
    /// # 契約
    /// - 後: `to` へのつなぎが無い。ほかの並びは変わらない
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Self, u32))]
    fn part(&mut self, to: u32) {
        self.0.retain(|link| link.to != to);
    }
}

/// 付ける組を決める、面の種類と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shape {
    /// DDSCAPS_TEXTURE の面か。
    pub(super) texture: bool,
    /// DDSCAPS_ZBUFFER の面か。
    pub(super) depth: bool,
    /// 幅と高さ。
    pub(super) size: (u32, u32),
}

impl Shape {
    /// 面 `surface` の種類と大きさ。
    ///
    /// # 契約
    /// - 後: 性質の旗と画素の並びの大きさ
    ///
    /// 篩型で絞らない: 状態を見るだけ
    #[flux_rs::spec(fn(&Surface) -> Self)]
    const fn of(surface: &Surface) -> Self {
        Self { texture: surface.is(DDSCAPS_TEXTURE), depth: surface.is(DDSCAPS_ZBUFFER), size: (surface.plane.width(), surface.plane.height()) }
    }

    /// 面 `held` をこの面に付けたときの間柄。
    ///
    /// # 契約
    /// - 後: 種類が同じなら輪、違えば `held` が深度の面かどうか @kani(ddraw_attached_kinds)
    ///
    /// 篩型で絞らない: 真偽の全ての組
    #[flux_rs::spec(fn(Self, Self) -> Role)]
    pub(super) const fn role(self, held: Self) -> Role {
        match (self.texture == held.texture && self.depth == held.depth, held.depth) {
            (true, _) => Role::Ring,
            (false, true) => Role::Depth,
            (false, false) => Role::Apart,
        }
    }

    /// 版 `version` の AddAttachedSurface が、種類と大きさの上で、面 `held` をこの面に付けられるか。
    ///
    /// # 契約
    /// - 後: 大きさが同じか、片方だけがテクスチャ。IDirectDrawSurface7 はさらに、片方だけが深度の面 @kani(ddraw_attached_kinds) @test(sake::guests ddattach::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, Self, SurfaceVersion) -> bool)]
    pub(super) const fn takes(self, held: Self, version: SurfaceVersion) -> bool {
        let fits = self.texture != held.texture || (self.size.0 == held.size.0 && self.size.1 == held.size.1);
        match version {
            SurfaceVersion::First | SurfaceVersion::Second | SurfaceVersion::Third | SurfaceVersion::Fourth => fits,
            SurfaceVersion::Seventh => fits && self.depth != held.depth,
        }
    }
}

/// 面 `this` に付いている面の本体。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 連鎖の次の面か、キューブマップのほかの面とミップマップの次の段 (作ったときの並び)、その後に、AddAttachedSurface で付けた面 (新しい順) @test(sake::guests ddattach::the_default_host_matches_windows) @test(sake::guests ddmips::the_default_host_matches_windows) @test(sake::guests ddowner::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ddraw, &str, u32) -> Result<Vec<u32>, End>)]
fn attachments(ddraw: &Ddraw, api: &'static str, this: u32) -> Result<Vec<u32>, End> {
    let current = surface(ddraw, api, this)?;
    let mut attached = match &current.chain {
        Chain::None => Vec::new(),
        Chain::Front { next, backs: _ } | Chain::Back { next } => vec![*next],
        Chain::Whole { parts } | Chain::Part { parts } => parts.clone(),
    };
    for link in current.links.all() {
        attached.push(core_of(ddraw, link.to));
    }
    Ok(attached)
}

/// 面 `held` を面 `this` に付けるときの間柄か、付けられないときのエラー。
///
/// # 契約
/// - 拒む: 面でなければ `End`。別の DirectDraw の面の組、輪に入っている面や連鎖・ミップマップの面を付ける輪、深度でない違う種類のビデオメモリとシステムメモリの組、IDirectDrawSurface7 より前の版の二つ目の深度は `End`
/// - 後: もう付いている面なら DDERR_SURFACEALREADYATTACHED。自分自身、[`Shape::takes`] で付けられない組、IDirectDrawSurface7 の二つ目の深度、システムメモリの面へのビデオメモリの深度は DDERR_CANNOTATTACHSURFACE。ほかは間柄 @test(sake::guests ddattach::the_default_host_matches_windows) @test(sake::guests dddepth::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ddraw, &str, u32, u32) -> Result<Result<Role, u32>, End>)]
fn joining(ddraw: &Ddraw, api: &'static str, this: u32, held: u32) -> Result<Result<Role, u32>, End> {
    const DDERR_CANNOTATTACHSURFACE: u32 = 0x8876_000A;
    const DDERR_SURFACEALREADYATTACHED: u32 = 0x8876_019A;
    let (onto, other) = (surface(ddraw, api, this)?, surface(ddraw, api, held)?);
    let at = core_of(ddraw, held);
    for link in onto.links.all() {
        if core_of(ddraw, link.to) == at {
            return Ok(Err(DDERR_SURFACEALREADYATTACHED));
        }
    }
    let version = surface_version(ddraw, api, this)?;
    if at == core_of(ddraw, this) || !Shape::of(onto).takes(Shape::of(other), version) {
        return Ok(Err(DDERR_CANNOTATTACHSURFACE));
    }
    let role = Shape::of(onto).role(Shape::of(other));
    let (above, below) = (onto.is(DDSCAPS_VIDEOMEMORY), other.is(DDSCAPS_VIDEOMEMORY));
    let unmeasured = match role {
        Role::Ring => above != below || other.links.latest(Role::Ring).is_some() || !matches!((&onto.chain, &other.chain), (Chain::None, Chain::None)),
        Role::Depth => {
            let second = onto.zbuf().is_some();
            if (below && !above) || (second && version == SurfaceVersion::Seventh) {
                return Ok(Err(DDERR_CANNOTATTACHSURFACE));
            }
            second
        }
        Role::Apart => above != below,
    };
    if unmeasured || core_of(ddraw, onto.owner.face) != core_of(ddraw, other.owner.face) {
        return Err(unsupported(api, DdrawCase::OtherAttachment));
    }
    Ok(Ok(role))
}

/// # 契約
/// - 拒む: 面でない引数なら `End`。ほかは [`joining`] に従う
/// - 後: NULL は DDERR_INVALIDPARAMS、付けられない面は [`joining`] のエラー。ほかは渡された版の番地を付けてその参照を一つ増やし DD_OK。
///   輪になるなら、付けた面は `this` の次だった面 (無ければ `this`) を次の面にする @test(sake::guests ddattach::the_default_host_matches_windows) @test(sake::guests ddowner::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で止まる
/// - 順序: 付けられることを確かめてから参照を増やす
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn add_attached_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, attached): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::AddAttachedSurface";
    surface(ctx.dll(), API, this)?;
    if attached == 0 {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    let role = match joining(ctx.dll(), API, this, attached)? {
        Ok(role) => role,
        Err(error) => return Ok(Reply::Return(error)),
    };
    retain(ctx, API, attached)?;
    let onto = &mut surface_mut(ctx.dll_mut(), API, this)?.links;
    let before = onto.latest(Role::Ring);
    if role == Role::Ring && let Some(next) = before {
        onto.part(next.to);
    }
    onto.join(Link { to: attached, counted: true, role });
    if role == Role::Ring {
        let next = before.unwrap_or(Link { to: this, counted: false, role });
        surface_mut(ctx.dll_mut(), API, attached)?.links.join(next);
    }
    Ok(Reply::Return(DD_OK))
}

/// 面 `this` に付けた、参照を持つつなぎ `link` を外す。輪なら、外した面の次の面を `this` の次の面にする。
///
/// # 契約
/// - 拒む: 面でなければ `End`。互いに参照を持つ二つの面の輪は `End`
/// - 後: `link` が無く、外した面の参照が一つ減る。輪の残りの面が `this` でなければ、`this` がその参照を持って付ける @test(sake::guests ddattach::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 外した後で参照を手放せずに止まる
/// - 順序: つなぎ直してから参照を手放す
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, Link) -> Result<(), End>)]
pub(super) fn unhook(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, link: Link) -> Result<(), End> {
    let after = match link.role {
        Role::Ring => surface(ctx.dll(), api, link.to)?.links.latest(Role::Ring),
        Role::Depth | Role::Apart => None,
    };
    let closed = after.is_some_and(|next| core_of(ctx.dll(), next.to) == core_of(ctx.dll(), this));
    if closed && after.is_some_and(|next| next.counted) {
        return Err(unsupported(api, DdrawCase::OtherAttachment));
    }
    surface_mut(ctx.dll_mut(), api, this)?.links.part(link.to);
    if let Some(next) = after {
        surface_mut(ctx.dll_mut(), api, link.to)?.links.part(next.to);
        if !closed {
            // 実機: 参照の無いつなぎも、つなぎ直すと参照を持つ (ddattach.golden の two の最後の refs)。
            if !next.counted {
                retain(ctx, api, next.to)?;
            }
            surface_mut(ctx.dll_mut(), api, this)?.links.join(Link { counted: true, ..next });
        }
    }
    drop_ref(ctx, link.to)?;
    Ok(())
}

/// # 契約
/// - 拒む: 面でなければ `End`。参照の無いつなぎを名指しで外すか、ほかの付いた面と一緒に外すなら `End`。ほかは [`unhook`] に従う
/// - 後: 0 でない旗は E_INVALIDARG。NULL なら付けた面を (無くても) 全て外して DD_OK で、輪で付けられただけの面なら DDERR_CANNOTDETACHSURFACE。付けたのと同じ番地 (版も同じ) なら外して DD_OK、違えば何もせず DDERR_SURFACENOTATTACHED。外した面の参照を一つ手放す @test(sake::guests ddattach::the_default_host_matches_windows) @test(sake::guests ddowner::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 外した後で参照を手放せずに止まる
/// - 順序: 外してから参照を手放す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn delete_attached_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, attached): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::DeleteAttachedSurface";
    const DDERR_CANNOTDETACHSURFACE: u32 = 0x8876_0014;
    const DDERR_SURFACENOTATTACHED: u32 = 0x8876_01CC;
    let links = surface(ctx.dll(), API, this)?.links.all().to_vec();
    if flags != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let lent = links.iter().any(|link| !link.counted && (attached == 0 || link.to == attached));
    if lent {
        if attached == 0 && links.len() == 1 {
            return Ok(Reply::Return(DDERR_CANNOTDETACHSURFACE));
        }
        return Err(unsupported(API, DdrawCase::OtherAttachment));
    }
    if attached != 0 && links.iter().all(|link| link.to != attached) {
        return Ok(Reply::Return(DDERR_SURFACENOTATTACHED));
    }
    for link in links {
        if attached == 0 || link.to == attached {
            unhook(ctx, API, this, link)?;
        }
    }
    Ok(Reply::Return(DD_OK))
}

/// 面 `this` に付いている面のうち、求めた性質 `asked` の初めの面。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: [`attachments`] の順で、[`Caps2::answers`] の初めの面。無ければ `None` @test(sake::guests ddrefs::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地や語はどの値でも (照らすだけ)
#[flux_rs::spec(fn(&Ddraw, &str, u32, Caps2) -> Result<Option<u32>, End>)]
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後や書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_attached_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, caps, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetAttachedSurface";
    let version = surface_version(ctx.dll(), API, this)?.attached();
    // 実機: 三つ目までの版は DDSCAPS を渡し、IDirectDrawSurface4 は DDSCAPS2 を渡すが最初の語だけを比べる。
    let asked = match surface_version(ctx.dll(), API, this)? {
        SurfaceVersion::Seventh => Caps2::read(&read_in(ctx, API, caps, Caps2::LEN)?)?,
        SurfaceVersion::First | SurfaceVersion::Second | SurfaceVersion::Third | SurfaceVersion::Fourth => Caps2 { caps: read_word(ctx, API, caps)?, ..Caps2::default() },
    };
    let Some(found) = answering(ctx.dll(), API, this, asked)? else {
        write_out(ctx, API, out, &0u32.to_le_bytes())?;
        return Ok(Reply::Return(DDERR_NOTFOUND));
    };
    let face = surface_face(ctx, API, found, version)?;
    lend(ctx, API, out, face)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 呼び返しが NULL なら E_INVALIDARG。[`attachments`] の面を順に、呼んだ版の [`super::faces::SurfaceVersion::attached`] の番地に参照を一つ足して呼び返す @test(sake::guests ddsurfq::the_default_host_matches_windows) @test(sake::guests ddowner::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やす途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn enum_attached_surfaces(ctx: &mut Ctx<'_, '_, Ddraw>, (this, context, target): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::EnumAttachedSurfaces";
    let version = surface_version(ctx.dll(), API, this)?.attached();
    if target == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let attached = attachments(ctx.dll(), API, this)?;
    let walk = Box::new(Walk::new(ctx.dll(), target, context, version, &attached)?);
    call_surface(ctx, walk)
}
