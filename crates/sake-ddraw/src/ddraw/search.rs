//! EnumSurfaces: 作った面を記述で選ぶ列挙と、作れる面の列挙。EnumAttachedSurfaces の呼び返しも同じ続きで回す。
//!
//! 規則は Windows 実機の出力 (guest/ddlisted.golden・guest/ddsearch.golden・guest/ddfound.golden)。

mod creatable;
#[cfg(test)]
use creatable::{FORMAT_ROUNDS, TRIED};
mod request;
pub use creatable::{Listed, Creatable};
pub(super) use request::{Search, answers};

use sake_save::Save;
use sake::win::leaf::Continues;
use sake::win::leaf;
use sake::win::state;
use sake::guest::Va;
use sake::win::args::{ComObject, Flags, Param};
use super::api::{DD_OK, DDERR_INVALIDCAPS, DDSD_BACKBUFFERCOUNT, DDSD_CAPS, DDSD_HEIGHT, DDSD_PIXELFORMAT, DDSD_WIDTH, E_INVALIDARG, read_in, read_word, surface};
use sake_ddraw_core::creation::{Kept, half_sized};
use sake_ddraw_core::creation::{DDSD_CKSRCBLT, DDSD_MIPMAPCOUNT, KNOWN_CAPS3};
use sake_ddraw_core::planning::{Body, plan, root_plane};
use super::desc::{DESC_LEN, Layout, PixelFormat, SurfaceDesc};
use sake_ddraw_core::planning::formats::colors;
use super::faces::{DrawVersion, SurfaceVersion};
use super::modes::MODES;
use super::query::DescForm;
use super::refs::{core_of, draw_version, retain, surface_face};
use super::surface::describe;
use super::{DDSCAPS_PRIMARYSURFACE, DDSCAPS_VIDEOMEMORY, Kind, Owner, Surface};
use sake_raster::pixels::Masks;
use sake::end::End;
use sake::guest::host_len;
use sake::win::Reply;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;

const API_ENUM: &str = "IDirectDraw7::EnumSurfaces";

const DDSD_LPSURFACE: u32 = 0x800;
const DDSD_CKDESTOVERLAY: u32 = 0x2000;
const DDSD_CKDESTBLT: u32 = 0x4000;
const DDSD_CKSRCOVERLAY: u32 = 0x8000;
const DDSD_KEYS: u32 = DDSD_CKDESTOVERLAY | DDSD_CKDESTBLT | DDSD_CKSRCOVERLAY | DDSD_CKSRCBLT;
const SIZED: u32 = DDSD_HEIGHT | DDSD_WIDTH;
const DDPF_RGB: u32 = 0x40;
/// dwCaps2 の、列挙でも断られるビット (dwCaps2 のほかの使えないビットは、列挙では合う面が無いだけになる)。
const DDSCAPS2_RESERVED: u32 = 0x1;
/// 実行バッファと、頂点バッファ・命令バッファの性質。
const BUFFERS: u32 = 0x380_0000;

/// 列挙の渡すもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Rest {
    /// 作った面の残り (末尾が次)。
    Made(Vec<Listed>),
    /// 作れる面の残り。
    Creatable(Creatable),
}

/// 面の列挙の続き: 呼び返しと、渡す面の版と、残り。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Walk {
    /// 呼び返しのアドレス。
    target: u32,
    /// 呼び返しに渡すデータ。
    context: u32,
    /// 渡す面の版。
    version: SurfaceVersion,
    /// 残り。
    rest: Rest,
}

impl Walk {
    /// 面 `surfaces` (渡す順) の列挙。
    ///
    /// # 契約
    /// - 拒む: 面のオブジェクトが無ければ `End` (内部の不変条件の違反)
    /// - 後: 並べた面を順に、`version` の番地と形の記述で渡す列挙 @test(sake::guests ddrefs::the_default_host_matches_windows)
    pub(super) fn new(ddraw: &Ddraw, target: u32, context: u32, version: SurfaceVersion, surfaces: &[u32]) -> Result<Self, End> {
        let mut rest = Vec::new();
        for at in surfaces.iter().rev() {
            let object = ddraw.objects.get(at).ok_or(sake::win::state("列挙の面のオブジェクト"))?;
            rest.push(Listed { at: *at, serial: object.serial });
        }
        Ok(Self { target, context, version, rest: Rest::Made(rest) })
    }
}

/// 並べた面の末尾から、もう無い面を除いて取り出した、まだある面。
///
/// # 契約
/// - 後: まだある最後の面の番地。無ければ `None` @test(sake::guests ddenumref::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Vec<Listed>, &Ddraw) -> Option<u32>)]
fn next_live(rest: &mut Vec<Listed>, ddraw: &Ddraw) -> Option<u32> {
    while let Some(listed) = rest.pop() {
        if let Some(surface) = listed.live(ddraw) {
            return Some(surface);
        }
    }
    None
}

/// 次の面か記述で呼び返しを呼ぶ。残りが無ければ DD_OK で終える。
///
/// 実機 (guest/ddenumref.golden): 呼び返しへ渡す面は参照を一つ足してある (呼び返しの中で 2、手放さなければ列挙の後も 2)。
/// まだ渡していない面を呼び返しの中で参照が尽きるまで手放すと、その面は渡さない (drop-calls=1)。作れる面の列挙の面は NULL。
///
/// # 契約
/// - 拒む: 参照の数か区画が尽きれば `Limit`
/// - 後: もう無い面を除いて、まだある次の面に参照を一つ足し、列挙の版の番地と記述で呼び返しを呼ぶ。作れる面なら NULL と記述で呼ぶ。続きは残り。
///   残りが無ければ DD_OK @test(sake::guests ddenumref::the_default_host_matches_windows) @test(sake::guests ddrefs::the_default_host_matches_windows) @test(sake::guests ddsearch::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 版の番地を作った後で参照の数が尽きる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, Walk) -> Result<Reply, End>)]
pub(super) fn call_surface(ctx: &mut Ctx<'_, '_, Ddraw>, mut walk: Walk) -> Result<Reply, End> {
    let version = walk.version;
    let given = match &mut walk.rest {
        Rest::Creatable(creatable) => creatable.next()?.map(|desc| (0, desc)),
        Rest::Made(rest) => match next_live(rest, ctx.dll()) {
            None => None,
            Some(core) => {
                let face = surface_face(ctx, API_ENUM, core, version)?;
                retain(ctx, API_ENUM, face)?;
                Some((face, describe(surface(ctx.dll(), API_ENUM, core)?, 0, version.form()).bytes_of(version.form())))
            }
        },
    };
    let Some((face, desc)) = given else { return Ok(Reply::Return(DD_OK)) };
    let args = vec![Arg::Value(face), Arg::Block(desc), Arg::Value(walk.context)];
    Ok(leaf::call(ctx, walk.target, args, &walk.clone()))
}

/// # 契約
/// - 拒む: DirectDraw 本体でないか、読めない記述なら `End`
/// - 後: 実機どおり、この DirectDraw の面のうち旗と記述の選ぶものを作ったのと逆の順で、呼んだ版の面の番地に参照を一つ足して呼び返す。
///   作れる面の列挙なら [`Creatable`]。呼び返しが NULL か、四つの組でない旗か、作った面の全てでないのに記述が NULL か、記述の大きさが版のものでなければ
///   E_INVALIDARG、次に [`Search::accepts`] の誤り @test(sake::guests ddlisted::the_default_host_matches_windows) @test(sake::guests ddsearch::the_default_host_matches_windows) @test(sake::guests ddrefs::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 記述を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Va, Param, Va)) -> Result<Reply, End>)]
pub(super) fn enum_surfaces(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, desc, context, target): (ComObject, Flags, Va, Param, Va)) -> Result<Reply, End> {
    let draw = draw_version(ctx.dll(), API_ENUM, this.0)?;
    let version = draw.surface();
    let form = version.form();
    let Some(search) = Search::of_flags(flags.0) else { return Ok(Reply::Return(E_INVALIDARG)) };
    if target.get() == 0 || desc.get() == 0 && search != Search::All || desc.get() != 0 && read_word(ctx, API_ENUM, desc.get())? != form.size() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // DDSURFACEDESC は DDSURFACEDESC2 の先頭と同じ並びなので、後ろの欄を 0 にして読む。
    let mut bytes = if desc.get() == 0 { Vec::new() } else { read_in(ctx, API_ENUM, desc.get(), form.size())? };
    bytes.resize(host_len(DESC_LEN), 0);
    let asked = SurfaceDesc::read(&bytes).ok_or(state("構造体の長さ"))?;
    if let Err(error) = search.accepts(&asked) {
        return Ok(Reply::Return(error));
    }
    if search == Search::Creatable {
        let (width, height) = super::needs::screen_size(ctx);
        let rest = Rest::Creatable(Creatable {
            asked,
            this: this.0,
            version: draw,
            exclusive: super::api::device(ctx.dll(), API_ENUM, this.0)?.exclusive,
            width,
            height,
            size: 0,
            round: 0,
            format: 0,
        });
        return call_surface(ctx, Walk { target: target.get(), context: context.0, version, rest });
    }
    // 実機: 面は作ったのと逆の順で並ぶ (ddcaps.golden — 先に 3D の面)。
    let mut surfaces = Vec::new();
    for at in ctx.dll().table.children(core_of(ctx.dll(), this.0)).into_iter().rev() {
        let Kind::Surface(made) = super::api::kind(ctx.dll(), API_ENUM, at)? else { continue };
        let wanted = match search {
            Search::Match => answers(&asked, &describe(made, 0, form)),
            Search::Other => !answers(&asked, &describe(made, 0, form)),
            Search::All | Search::Creatable => true,
        };
        if wanted {
            surfaces.push(at);
        }
    }
    let walk = Walk::new(ctx.dll(), target.get(), context.0, version, &surfaces)?;
    call_surface(ctx, walk)
}

/// 呼び返しが戻った後。作った面の列挙で 0 ならそこで止めて DD_OK、さもなければ残りの面のうちまだある次の面を呼ぶ。
/// 実機: 作れる面の列挙は 0 でも止まらない (guest/ddlisted.golden)。
///
/// # 契約
/// - 拒む: 参照の数か区画が尽きれば `Limit`
/// - 後: 作った面の列挙で結果が 0 なら DD_OK、さもなければ残りの面で [`call_surface`] @test(sake::guests ddcaps::the_default_host_matches_windows) @test(sake::guests ddenumref::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`call_surface`] に従う @test(sake::guests ddenumref::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, Walk, u32) -> Result<Reply, End>)]
pub fn enum_surfaces_returned(ctx: &mut Ctx<'_, '_, Ddraw>, walk: Walk, result: u32) -> Result<Reply, End> {
    if result == 0 && matches!(walk.rest, Rest::Made(_)) {
        return Ok(Reply::Return(DD_OK));
    }
    call_surface(ctx, walk)
}


impl Continues for Ddraw {
    fn returned(ctx: &mut Ctx<'_, '_, Ddraw>, walk: Walk, result: u32, _contents: &[Vec<u8>]) -> Result<Reply, End> {
        enum_surfaces_returned(ctx, walk, result)
    }
}

#[cfg(test)]
mod tests {
    use super::{Creatable, FORMAT_ROUNDS, MODES, TRIED};
    use super::super::desc::SurfaceDesc;
    use super::super::faces::DrawVersion;
    use sake_save::{read, write};

    fn start(flags: u32) -> Creatable {
        let mut asked = SurfaceDesc { flags, ..SurfaceDesc::default() };
        asked.format.flags = super::DDPF_RGB;
        Creatable { asked, this: 1, version: DrawVersion::Seventh, exclusive: false, width: 640, height: 480, size: 0, round: 0, format: 0 }
    }

    /// 大きさも形式も無い記述は、表示モードの大きさごとに、四つの形式を決まった回数ずつ試す。途中のどこで書いて読んでも
    /// 続きは同じで、書いたものの長さは残りの数によらない。
    #[test]
    fn the_walk_is_a_position() {
        let mut walk = start(super::DDSD_PIXELFORMAT);
        let long = write(&walk).len() + 8;
        for (width, height, _) in MODES {
            for _ in 0..FORMAT_ROUNDS {
                for format in &TRIED {
                    let bytes = write(&walk);
                    assert!(bytes.len() <= long);
                    walk = read(&bytes).unwrap();
                    let desc = walk.tried().unwrap();
                    assert_eq!((desc.width, desc.height, desc.format.bits), (*width, *height, format.bits));
                    walk.step();
                }
            }
        }
        assert_eq!(walk.tried(), None);
    }

    /// 大きさのある記述で、形式を替えないものは、その記述だけを一回試す。
    #[test]
    fn a_sized_desc_is_tried_once() {
        let mut walk = start(super::SIZED);
        assert_eq!(walk.tried(), Some(walk.asked));
        walk.step();
        assert_eq!(walk.tried(), None);
    }
}
