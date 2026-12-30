//! 決めた計画 ([`super::create::plan`]) のとおりに面を作る: 画素のメモリを確保し、連鎖やミップマップの面をつなぐ。

use crate::ddraw::faces::Interfaced as _;
use sake_raster::geom::Size;
use sake::guest::Va;
use sake::win::args::ComObject;
use super::api::{CO_E_NOTINITIALIZED, not_initialized, DD_OK, DDERR_NOCOOPERATIVELEVELSET, DDERR_PRIMARYSURFACEALREADYEXISTS, E_INVALIDARG, device, device_mut, read_in, read_word, surface_mut, write_out};
use sake_raster::surface::plane::{Cell, Format, Plane};
use sake_ddraw_core::creation::{DDSCAPS2_MIPMAPSUBLEVEL, Level, Link, Member, faces_below, first_face};

use super::create::{Body, Group, Pixels, Plan, plan};
use super::desc::{Caps2, DESC_LEN, Layout, SurfaceDesc};
use super::faces::{Direct3dVersion, Maker, SurfaceVersion};
use super::refs::{d3d_face, draw_version, new_object, owned_by, retain};
use super::surface::screen;
use super::{Backing, Chain, DDSCAPS_TEXTURE, Kind, Owner, Surface};
use super::flip::chain_ring;
use sake::end::End;
use sake::guest::{PageLen, host_len};
use sake::win::api::unsupported;
use crate::ddraw::cases::DdrawCase;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::{Reply, state};

const API: &str = "IDirectDraw7::CreateSurface";

/// 面を作る。記述は、作る面の版の形 ([`SurfaceVersion::form`])。
///
/// # 契約
/// - 拒む: DirectDraw 本体でない、集約、測っていない組、読めない記述か書けない出力先なら `End`。場所が尽きれば `Limit`。記述の大きさが違えば E_INVALIDARG。ほかは出力先に NULL を書いて、
///   [`plan`] のエラー、協調レベルを決める前の面は DDERR_NOCOOPERATIVELEVELSET、二つ目の主面は DDERR_PRIMARYSURFACEALREADYEXISTS @test(sake::guests ddcreate::the_default_host_matches_windows) @test(sake::guests ddmany::the_default_host_matches_windows)
/// - 後: 計画の面を作り、作ったインターフェイスのものにして (主面なら本体に覚えて)、その番地を書いて DD_OK @test(sake::guests ddver::the_default_host_matches_windows) @test(sake::guests ddfaces::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 記述を読むために借りるか、メモリを確保した後や面を作った後で止まる
/// - 順序: メモリを確保してから面を作り、主面を覚え、番地を書く
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va, ComObject)) -> Result<Reply, End>)]
pub(super) fn create_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc, out, outer): (ComObject, Va, Va, ComObject)) -> Result<Reply, End> {
    if not_initialized(ctx.dll(), this.0) {
        return Ok(Reply::Return(CO_E_NOTINITIALIZED));
    }
    let version = draw_version(ctx.dll(), API, this.0)?;
    if outer.0 != 0 {
        return Err(unsupported(API, DdrawCase::Aggregation));
    }
    let size = version.surface().form().size();
    if read_word(ctx, API, desc.get())? != size {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // DDSURFACEDESC は DDSURFACEDESC2 の先頭と同じ並びなので、後ろの欄を 0 にして読む。
    let mut bytes = read_in(ctx, API, desc.get(), size)?;
    bytes.resize(host_len(DESC_LEN), 0);
    let desc = SurfaceDesc::read(&bytes).ok_or(state("構造体の長さ"))?;
    let device = device(ctx.dll(), API, this.0)?;
    let (level, primary) = (device.level, device.primary);
    let exclusive = device.exclusive;
    let depth = super::screen::depth_of(ctx, API, this.0)?;
    let refusal = match plan(version, &desc, exclusive).map(|plan| super::screen::shaded(plan, &desc, depth)) {
        Err(error) => error,
        Ok(_) if level.is_none() => DDERR_NOCOOPERATIVELEVELSET,
        Ok(plan) if plan.body == Body::Screen && replaceable(ctx, this.0, primary)? => DDERR_PRIMARYSURFACEALREADYEXISTS,
        Ok(plan) => {
            let front = make(ctx, this.0, &plan)?;
            write_out(ctx, API, out.get(), &front.to_le_bytes())?;
            return Ok(Reply::Return(DD_OK));
        }
    };
    write_out(ctx, API, out.get(), &[0; 4])?;
    Ok(Reply::Return(refusal))
}

/// 主面がもうあるか。表示の層の参照だけで残る主面は、手放して作り直せる。
fn replaceable(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, primary: Option<u32>) -> Result<bool, End> {
    let Some(primary) = primary else { return Ok(false) };
    let alone = device(ctx.dll(), API, this)?.display.held == Some(primary) && ctx.dll().objects.get(&primary).is_some_and(|object| object.refs == 1);
    if alone {
        super::screen::unhold(ctx, this)?;
    }
    Ok(!alone)
}

/// 計画の面を全て作る。根の面 (連鎖なら先頭) の番地を返す。
///
/// # 契約
/// - 拒む: 裏の面とミップマップの両方のある、測っていない組なら `End`。場所が尽きれば `Limit`
/// - 後: 一つの面か、輪につないだ連鎖か、段と面の付いた根の面。主面なら本体が覚える @test(sake::guests ddflip::the_default_host_matches_windows) @test(sake::guests ddmips::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中の面を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32, &Plan) -> Result<u32, End>)]
fn make(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, plan: &Plan) -> Result<u32, End> {
    let plane = match plan.body {
        Body::Screen => super::screen::screen_plane(ctx, API, this)?,
        Body::Commands(_) | Body::Pixels(_) => root_plane(super::needs::screen_size(ctx), plan)?,
    };
    let version = draw_version(ctx.dll(), API, this)?.surface();
    let root = match plan.group {
        Group::Chain(_) if plan.mipmaps.is_some() => return Err(unsupported(API, DdrawCase::FlipChainWithMipmaps)),
        Group::Chain(backs) => chain(ctx, this, plan, plane, backs)?,
        Group::One => {
            // 排他でないレベルの主面は、画素のメモリを持たず、クリッパのウィンドウへ描く。
            let windowed = plan.body == Body::Screen && !device(ctx.dll(), API, this)?.exclusive;
            let backing = if windowed { None } else { Some(backing(ctx, plane)?) };
            let owner = owned_by(ctx, API, this)?;
            root(ctx, this, Surface::new(owner, plan.traits(), plane, backing, version))?
        }
        Group::Parts { levels, faces } => parts(ctx, this, plan, plane, (levels, faces))?,
    };
    if plan.body == Body::Screen {
        device_mut(ctx.dll_mut(), API, this)?.primary = Some(root);
        let ring = match plan.group {
            Group::Chain(_) => chain_ring(ctx, API, root)?,
            Group::One | Group::Parts { .. } => vec![root],
        };
        super::screen::hold(ctx, this, (root, &ring))?;
    }
    Ok(root)
}

/// 画面の大きさが `size` のときの、根の面の画素の並び。
///
/// # 契約
/// - 拒む: 画面の大きさが面にできなければ `End` (内部の不変条件の違反)。全体のバイト数が 32 ビットに収まらない面は `End`
/// - 後: 主面なら画面の並び、実行バッファなら一行のバイト列、ほかは計画の大きさ・形式・行の幅の単位の並び @test(sake::guests ddmany::the_default_host_matches_windows)
pub(super) fn root_plane(size: (i32, i32), plan: &Plan) -> Result<Plane, End> {
    match plan.body {
        Body::Screen => screen(size),
        Body::Commands(bytes) => Plane::aligned(Size { width: bytes, height: 1 }, Format::Raw(Cell::Bits8), 4).ok_or(unsupported(API, DdrawCase::SurfaceTooLarge)),
        Body::Pixels(Pixels { width, height, format, align }) => Plane::aligned(Size { width, height }, format, align).ok_or(unsupported(API, DdrawCase::SurfaceTooLarge)),
    }
}

/// 並び `plane` の画素のメモリを確保する。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, Plane) -> Result<Backing, End>)]
fn backing(ctx: &mut Ctx<'_, '_, Ddraw>, plane: Plane) -> Result<Backing, End> {
    let reserved = PageLen::covering(plane.bytes()).ok_or(unsupported(API, DdrawCase::SurfaceTooLarge))?;
    let base = super::needs::allocate_pixels(ctx, reserved)?;
    Ok(Backing { pixels: base.get(), reserved: reserved.get() })
}

/// 面 `surface` を表に入れる。DirectDrawCreateEx の DirectDraw のテクスチャは、IDirect3D7 の参照も一つ持つ。
///
/// # 契約
/// - 拒む: 区画か参照の数が尽きれば `Limit`
/// - 後: 参照 1 の面の番地 @test(sake::guests ddowner::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で区画が尽きる
/// - 順序: 参照を増やしてから面を作る
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32, Surface) -> Result<u32, End>)]
fn root(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, surface: Surface) -> Result<u32, End> {
    let mut surface = surface;
    if device(ctx.dll(), API, this)?.maker == Maker::Ex && surface.is(DDSCAPS_TEXTURE) {
        let face = d3d_face(ctx, API, this, Direct3dVersion::Seventh)?;
        retain(ctx, API, face)?;
        surface.d3d7 = Some(face);
    }
    insert(ctx, surface)
}

/// 面 `surface` を、作った版のインターフェイスで表に入れる。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, Surface) -> Result<u32, End>)]
fn insert(ctx: &mut Ctx<'_, '_, Ddraw>, surface: Surface) -> Result<u32, End> {
    let version: SurfaceVersion = surface.faces.made();
    new_object(ctx, version.interface(), Kind::Surface(Box::new(surface)))
}

/// 画素のメモリを確保して、持ち主の参照を持つ面を作る。
///
/// # 契約
/// - 拒む: DirectDraw でなければ `End`。場所が尽きれば `Limit`
/// - 後: まだ連鎖にも組にも入っていない面 @test(sake::guests ddflip::the_default_host_matches_windows) @test(sake::guests ddmips::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 画素を確保した後で止まる
fn fresh(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, plan: &Plan, plane: Plane, version: SurfaceVersion) -> Result<Surface, End> {
    let pixels = backing(ctx, plane)?;
    let owner = owned_by(ctx, API, this)?;
    Ok(Surface::new(owner, plan.traits(), plane, Some(pixels), version))
}

/// Flip の連鎖を作る: 先頭と `backs` 個の裏の面を輪につなぎ、それぞれ画素のメモリを持たせる。
///
/// # 契約
/// - 拒む: 面の数が表せなければ `End`。場所が尽きれば `Limit`
/// - 後: 先頭と裏の面を輪の順につなぎ、先頭の番地。最初の裏の面だけが DDSCAPS_BACKBUFFER を持つ @test(sake::guests ddflip::the_default_host_matches_windows) @test(sake::guests ddmips::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — メモリの確保や面を作った後で止まる
/// - 順序: 面を順に作り、全部作ってからつなぐ
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32, &Plan, Plane, u32) -> Result<u32, End>)]
fn chain(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, plan: &Plan, plane: Plane, backs: u32) -> Result<u32, End> {
    let version = draw_version(ctx.dll(), API, this)?.surface();
    let count = backs.checked_add(1).ok_or(state("連鎖の面の数"))?;
    let mut ring = Vec::new();
    for position in 0..count {
        let mut surface = fresh(ctx, this, plan, plane, version)?;
        surface.chain = if position == 0 { Chain::Front { next: 0, backs } } else { Chain::Back { next: 0 } };
        surface.caps.caps = Link { caps: surface.caps.caps, position }.link_caps();
        ring.push(root(ctx, this, surface)?);
    }
    let front = *ring.first().ok_or(state("連鎖の先頭"))?;
    // 先頭は最初の裏の面へ、裏の面は次へ、最後は先頭へ。
    let after = ring.iter().copied().cycle().skip(1);
    for (at, following) in ring.iter().zip(after) {
        match &mut surface_mut(ctx.dll_mut(), API, *at)?.chain {
            Chain::Front { next, backs: _ } | Chain::Back { next } => *next = following,
            Chain::None | Chain::Whole { .. } | Chain::Part { .. } => return Err(state("連鎖の面が連鎖を持たない")),
        }
    }
    Ok(front)
}

/// ミップマップの段とキューブマップの面を作り、根の面へ付ける。
///
/// 実機: 根の面は一番下の旗の面の一番大きい段で、キューブマップのほかの面を旗の上から順に、その後に次の段を付ける。ほかの面も自らの次の段を付ける (guest/ddmips.golden)。
/// 根でない面は、作った DirectDraw の参照を持たない。
///
/// # 契約
/// - 拒む: 場所が尽きれば `Limit`
/// - 後: 根の面の番地 @test(sake::guests ddmips::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — メモリの確保や面を作った後で止まる
/// - 順序: 下の段から作り、根の面を最後に作る
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32, &Plan, Plane, (u32, u32)) -> Result<u32, End>)]
fn parts(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, plan: &Plan, plane: Plane, (levels, faces): (u32, u32)) -> Result<u32, End> {
    let version = draw_version(ctx.dll(), API, this)?.surface();
    let first = first_face(faces);
    let mut attached = Vec::new();
    for face in faces_below(faces) {
        if face != first {
            let below = sublevels(ctx, this, plan, face, levels)?;
            attached.push(part(ctx, this, plan, (face, 0), (levels, below))?);
        }
    }
    attached.extend(sublevels(ctx, this, plan, first, levels)?);
    let mut surface = fresh(ctx, this, plan, plane, version)?;
    surface.chain = Chain::Whole { parts: attached };
    let root = root(ctx, this, surface)?;
    renumber(ctx.dll_mut(), root)?;
    Ok(root)
}

/// 面 `root` と付いている面を、実機の作る順に番号付け直す: 根が初めで、面ごとに段の大きいものから。
///
/// ここでは付ける先より先に付く面を作るので、番号を付け直さなければ列挙の順が逆になる。
///
/// # 契約
/// - 拒む: 付いている面が表に無ければ `End` (内部の不変条件の違反)
/// - 後: 根の番号が付いている面の番号より小さく、付いている面は次の段、ほかの面の旗の下からの順 @test(sake::guests ddfound::the_default_host_matches_windows)
/// - 失敗: 変えうる ddraw — 途中まで番号を付け直す
#[flux_rs::spec(fn(&mut Ddraw, u32) -> Result<(), End>)]
fn renumber(ddraw: &mut Ddraw, root: u32) -> Result<(), End> {
    let mut rest = vec![root];
    while let Some(at) = rest.pop() {
        let serial = ddraw.made;
        ddraw.made = serial.saturating_add(1);
        ddraw.objects.get_mut(&at).ok_or(state("作った面のオブジェクト"))?.serial = serial;
        match &super::api::surface(ddraw, API, at)?.chain {
            Chain::Whole { parts } | Chain::Part { parts } => {
                // 同じ面の次の段が、キューブマップのほかの面より先。ほかの面は、付いている並びの逆 (旗の下から順) に作られる。
                for sublevel in [false, true] {
                    for part in parts {
                        if (super::api::surface(ddraw, API, *part)?.caps.caps2 & DDSCAPS2_MIPMAPSUBLEVEL != 0) == sublevel {
                            rest.push(*part);
                        }
                    }
                }
            }
            Chain::None | Chain::Front { .. } | Chain::Back { .. } => {}
        }
    }
    Ok(())
}

/// キューブマップの面 `face` (キューブマップでなければ 0) の、一番大きい段より下の段を作る。
///
/// # 契約
/// - 拒む: 場所が尽きれば `Limit`
/// - 後: 二つ目の段の番地 (段が一つなら `None`)。段はそれぞれ次の段を付ける @test(sake::guests ddmips::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — メモリの確保や面を作った後で止まる
/// - 順序: 一番小さい段から作る
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32, &Plan, u32, u32) -> Result<Option<u32>, End>)]
fn sublevels(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, plan: &Plan, face: u32, levels: u32) -> Result<Option<u32>, End> {
    let mut below = None;
    for level in (1..levels).rev() {
        below = Some(part(ctx, this, plan, (face, level), (levels, below))?);
    }
    Ok(below)
}

/// 根でない面を一つ作る: キューブマップの面 `face` の段 `level`。`levels` は全ての段の数、`below` は次の段。
///
/// # 契約
/// - 拒む: 場所が尽きれば `Limit`
/// - 後: 辺を段の数だけ半分にした (1 画素を下回らない) 面の番地。一番大きい段のほかは DDSCAPS2_MIPMAPSUBLEVEL を持つ。記述の色のキーは根の面だけが持つ @test(sake::guests ddparts::the_default_host_matches_windows) @test(sake::guests ddmips::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — メモリを確保した後で止まる
/// - 順序: メモリを確保してから面を作る
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32, &Plan, (u32, u32), (u32, Option<u32>)) -> Result<u32, End>)]
fn part(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, plan: &Plan, (face, level): (u32, u32), (levels, below): (u32, Option<u32>)) -> Result<u32, End> {
    let Body::Pixels(Pixels { width, height, format, align }) = plan.body else { return Err(state("大きさの無い面のミップマップ")) };
    let shrink = |side: u32| side.unbounded_shr(level).max(1);
    let plane = Plane::aligned(Size { width: shrink(width), height: shrink(height) }, format, align).ok_or(state("ミップマップの段の大きさ"))?;
    let version = draw_version(ctx.dll(), API, this)?.surface();
    let sublevel = if level > 0 { DDSCAPS2_MIPMAPSUBLEVEL } else { 0 };
    let caps2 = Member { caps2: plan.caps.caps2, face }.face_caps2();
    let caps = Caps2 { caps2: caps2 | sublevel, ..plan.caps };
    let mipmaps = plan.mipmaps.and(Level { levels, level }.left());
    let pixels = backing(ctx, plane)?;
    let surface = Surface::new(Owner::borrowed(this), plan.traits(), plane, Some(pixels), version);
    insert(ctx, Surface { caps, mipmaps, key: None, chain: Chain::Part { parts: below.into_iter().collect() }, ..surface })
}
