//! EnumSurfaces: 作った面を記述で選ぶ列挙と、作れる面の列挙。EnumAttachedSurfaces の呼び返しも同じ続きで回す。
//!
//! 規則は Windows 実機の出力 (guest/ddlisted.golden・guest/ddsearch.golden・guest/ddfound.golden)。

use super::api::{DD_OK, DDERR_INVALIDCAPS, DDSD_BACKBUFFERCOUNT, DDSD_CAPS, DDSD_HEIGHT, DDSD_PIXELFORMAT, DDSD_WIDTH, E_INVALIDARG, read_in, read_word, surface};
use super::create::{Body, DDSD_CKSRCBLT, DDSD_KEPT, DDSD_MIPMAPCOUNT, DDSD_TEXTURESTAGE, KNOWN_CAPS3, plan};
use super::desc::{DESC_LEN, Layout, PixelFormat, SurfaceDesc};
use super::formats::colors;
use super::faces::{DrawVersion, SurfaceVersion};
use super::make::root_plane;
use super::modes::MODES;
use super::query::DescForm;
use super::refs::{children, core_of, draw_version, retain, surface_face};
use super::surface::describe;
use super::{DDSCAPS_PRIMARYSURFACE, DDSCAPS_VIDEOMEMORY, Kind, Owner, Surface};
use crate::win::pixels::Masks;
use crate::end::End;
use crate::guest::host_len;
use crate::win::Reply;
use crate::win::callback::{Arg, Callback, Then};
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;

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

/// EnumSurfaces の旗の求める列挙。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Search {
    /// 作った面の全て (DDENUMSURFACES_ALL | DOESEXIST)。
    All,
    /// 記述に合う、作った面 (MATCH | DOESEXIST)。
    Match,
    /// 記述に合わない、作った面 (NOMATCH | DOESEXIST)。
    Other,
    /// 記述のように作れる面 (MATCH | CANBECREATED)。
    Creatable,
}

impl Search {
    /// 旗 `flags` の求める列挙。
    ///
    /// # 契約
    /// - 拒む: 四つの組のほかの旗なら `None` @test(sake::guests ddlisted::the_default_host_matches_windows)
    /// - 後: 組の列挙 @kani(ddraw_search_flags) @test(sake::guests ddlisted::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 旗はどの値でも (照らすだけ)
    #[flux_rs::spec(fn(u32) -> Option<Search>)]
    pub(super) const fn of_flags(flags: u32) -> Option<Self> {
        match flags {
            0x11 => Some(Self::All),
            0x12 => Some(Self::Match),
            0x14 => Some(Self::Other),
            0x0a => Some(Self::Creatable),
            _ => None,
        }
    }

    /// 記述 `desc` を読めるか。
    ///
    /// # 契約
    /// - 拒む: DDSD_LPSURFACE は E_INVALIDARG、次に dwCaps4 と、使えない dwCaps3 と dwCaps2 の 0x1 は DDERR_INVALIDCAPS (DDSD_CAPS が無くても)、次に幅と高さの片方だけと
    ///   バッファの性質は E_INVALIDARG、作れる面の列挙ではキーも E_INVALIDARG @test(sake::guests ddsearch::the_default_host_matches_windows) @test(sake::guests ddfound::the_default_host_matches_windows)
    /// - 後: ほかの記述は `Ok`
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(Search, &SurfaceDesc) -> Result<(), u32>)]
    pub(super) const fn accepts(self, desc: &SurfaceDesc) -> Result<(), u32> {
        if desc.flags & DDSD_LPSURFACE != 0 {
            return Err(E_INVALIDARG);
        }
        if desc.caps.caps4 != 0 || desc.caps.caps3 & !KNOWN_CAPS3 != 0 || desc.caps.caps2 & DDSCAPS2_RESERVED != 0 {
            return Err(DDERR_INVALIDCAPS);
        }
        let one_side = !matches!(desc.flags & SIZED, 0 | SIZED);
        if one_side || desc.caps.caps & BUFFERS != 0 || matches!(self, Self::Creatable) && desc.flags & DDSD_KEYS != 0 { Err(E_INVALIDARG) } else { Ok(()) }
    }
}

/// 記述 `asked` に、作った面の記述 `made` が合うか。
///
/// # 契約
/// - 後: `asked` の旗のある性質 (三つの語)・高さ・幅・形式 (大きさの欄も)・裏の面の数・段の数・転送元のキーが全て同じなら真。転送先のキーは 0 だけに合い、
///   オーバレイのキーには合わない。ほかの旗は見ない @test(sake::guests ddsearch::the_default_host_matches_windows) @test(sake::guests ddfound::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&SurfaceDesc, &SurfaceDesc) -> bool)]
pub(super) fn answers(asked: &SurfaceDesc, made: &SurfaceDesc) -> bool {
    let free = |flag: u32| asked.flags & flag == 0;
    (free(DDSD_CAPS) || asked.caps == made.caps)
        && (free(DDSD_HEIGHT) || asked.height == made.height)
        && (free(DDSD_WIDTH) || asked.width == made.width)
        && (free(DDSD_PIXELFORMAT) || asked.format == made.format)
        && (free(DDSD_BACKBUFFERCOUNT) || asked.back_buffers == made.back_buffers)
        && (free(DDSD_MIPMAPCOUNT) || asked.mipmaps == made.mipmaps)
        && (free(DDSD_CKSRCBLT) || asked.src_blt == made.src_blt)
        && (free(DDSD_CKDESTBLT) || asked.dest_blt == made.dest_blt)
        && free(DDSD_CKDESTOVERLAY | DDSD_CKSRCOVERLAY)
}

/// 列挙を始めたときに並べた面: 番地と作った順の番号 ([`super::Object::serial`])。
///
/// 呼び返しの中でゲストは面を手放し (参照が尽きれば消える)、同じ番地に新しいオブジェクトを作りうる。並べたときに
/// 確かめた「面がある」は、呼び返しが戻った後には信じられない。並べた面へは [`Listed::live`] で照らし直してからだけ
/// 届く (番地だけを取り出す口は無い)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listed {
    at: u32,
    serial: u64,
}

impl Listed {
    /// 並べた面が今もあれば (同じ番地に同じ番号の面)、その番地。
    ///
    /// # 契約
    /// - 拒む: 番地のオブジェクトが無いか、番号が違うか (後から作った別のオブジェクト)、面でなければ `None`
    /// - 後: 並べた面の番地 @test(sake::guests ddenumref::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(Listed, &Ddraw) -> Option<u32>)]
    fn live(self, ddraw: &Ddraw) -> Option<u32> {
        let object = ddraw.objects.get(&self.at)?;
        (object.serial == self.serial && matches!(object.kind, Kind::Surface(_))).then_some(self.at)
    }
}

/// 参照機の表示装置が持つ表示モードの数。RGB の形式を指定した「作れる面」の列挙は、形式の組をモードの数だけ繰り返す
/// (guest/ddsearch.golden の repeats)。
const FORMAT_ROUNDS: u32 = 219;

/// 「作れる面」の列挙が試す形式。
const TRIED: [PixelFormat; 4] = [
    PixelFormat { size: 0, flags: 0x60, four_cc: 0, bits: 8, masks: [0; 4] },
    PixelFormat { size: 0, flags: DDPF_RGB, four_cc: 0, bits: 16, masks: colors(Masks::RGB565, 0) },
    PixelFormat { size: 0, flags: DDPF_RGB, four_cc: 0, bits: 24, masks: colors(Masks::RGB888, 0) },
    PixelFormat { size: 0, flags: DDPF_RGB, four_cc: 0, bits: 32, masks: colors(Masks::RGB888, 0) },
];

/// 作れる面の列挙の残り: 大きさごとに、作れる形式の記述の組を `rounds` 回ずつ渡す。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Creatable {
    /// 大きさごとの記述の組 (末尾が次)。
    sizes: Vec<Vec<Vec<u8>>>,
    /// 組を渡す回数。
    rounds: u32,
    /// 末尾の組を渡し終えた回数。
    round: u32,
    /// 末尾の組の次の記述。
    at: usize,
}

impl Creatable {
    /// 次の記述。
    ///
    /// # 契約
    /// - 拒む: 残りが無ければ `None`
    /// - 後: 大きさごとに、組を順に `rounds` 回 @test(sake::guests ddsearch::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 組はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&mut Self) -> Option<Vec<u8>>)]
    fn next(&mut self) -> Option<Vec<u8>> {
        loop {
            let group = self.sizes.last()?;
            if let Some(desc) = group.get(self.at) {
                self.at = self.at.saturating_add(1);
                return Some(desc.clone());
            }
            self.at = 0;
            self.round = self.round.saturating_add(1);
            if group.is_empty() || self.round >= self.rounds {
                self.round = 0;
                self.sizes.pop();
            }
        }
    }
}

/// 列挙の渡すもの。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Rest {
    /// 作った面の残り (末尾が次)。
    Made(Vec<Listed>),
    /// 作れる面の残り。
    Creatable(Creatable),
}

/// 面の列挙の続き: 呼び返しと、渡す面の版と、残り。
#[derive(Clone, Debug, PartialEq, Eq)]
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
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Ddraw, u32, u32, SurfaceVersion, &[u32]) -> Result<Walk, End>)]
    pub(super) fn new(ddraw: &Ddraw, target: u32, context: u32, version: SurfaceVersion, surfaces: &[u32]) -> Result<Self, End> {
        let mut rest = Vec::new();
        for at in surfaces.iter().rev() {
            let object = ddraw.objects.get(at).ok_or(crate::win::state("列挙の面のオブジェクト"))?;
            rest.push(Listed { at: *at, serial: object.serial });
        }
        Ok(Self { target, context, version, rest: Rest::Made(rest) })
    }
}

/// 並べた面の末尾から、もう無い面を除いて取り出した、まだある面。
///
/// # 契約
/// - 拒む: なし
/// - 後: まだある最後の面の番地。無ければ `None` @test(sake::guests ddenumref::the_default_host_matches_windows)
/// - 変える: rest
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 版の番地を作った後で参照の数が尽きる
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, Box<Walk>) -> Result<Reply, End>)]
pub(super) fn call_surface(ctx: &mut Ctx<'_, '_, Ddraw>, mut walk: Box<Walk>) -> Result<Reply, End> {
    let version = walk.version;
    let given = match &mut walk.rest {
        Rest::Creatable(creatable) => creatable.next().map(|desc| (0, desc)),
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
    Ok(Reply::Call(Callback { target: walk.target, args, then: Then::DDrawEnumSurfaces(walk) }))
}

/// # 契約
/// - 拒む: DirectDraw 本体でないか、読めない記述なら `End`
/// - 後: 実機どおり、この DirectDraw の面のうち旗と記述の選ぶものを作ったのと逆の順で、呼んだ版の面の番地に参照を一つ足して呼び返す。
///   作れる面の列挙なら [`creatable`]。呼び返しが NULL か、四つの組でない旗か、作った面の全てでないのに記述が NULL か、記述の大きさが版のものでなければ
///   E_INVALIDARG、次に [`Search::accepts`] の誤り @test(sake::guests ddlisted::the_default_host_matches_windows) @test(sake::guests ddsearch::the_default_host_matches_windows) @test(sake::guests ddrefs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn enum_surfaces(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, desc, context, target): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let draw = draw_version(ctx.dll(), API_ENUM, this)?;
    let version = draw.surface();
    let form = version.form();
    let Some(search) = Search::of_flags(flags) else { return Ok(Reply::Return(E_INVALIDARG)) };
    if target == 0 || desc == 0 && search != Search::All || desc != 0 && read_word(ctx, API_ENUM, desc)? != form.size() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // DDSURFACEDESC は DDSURFACEDESC2 の先頭と同じ並びなので、後ろの欄を 0 にして読む。
    let mut bytes = if desc == 0 { Vec::new() } else { read_in(ctx, API_ENUM, desc, form.size())? };
    bytes.resize(host_len(DESC_LEN), 0);
    let asked = SurfaceDesc::read(&bytes)?;
    if let Err(error) = search.accepts(&asked) {
        return Ok(Reply::Return(error));
    }
    if search == Search::Creatable {
        let rest = Rest::Creatable(creatable(ctx, this, draw, &asked)?);
        return call_surface(ctx, Box::new(Walk { target, context, version, rest }));
    }
    // 実機: 面は作ったのと逆の順で並ぶ (ddcaps.golden — 先に 3D の面)。
    let mut surfaces = Vec::new();
    for at in children(ctx.dll(), core_of(ctx.dll(), this)).into_iter().rev() {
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
    let walk = Box::new(Walk::new(ctx.dll(), target, context, version, &surfaces)?);
    call_surface(ctx, walk)
}

/// 記述 `asked` のように作れる面の、呼び返しへ渡す記述。
///
/// # 契約
/// - 拒む: 画面の大きさが面にできないか、大きすぎる面なら `End`
/// - 後: 大きさの無い記述は、主面のほかは表示モードの大きさを順に試す。RGB の形式の記述は、その形式に代えて [`TRIED`] を [`FORMAT_ROUNDS`] 回ずつ試す
///   (大きさの欄だけは指定のまま)。CreateSurface の断る組は渡さない @test(sake::guests ddsearch::the_default_host_matches_windows) @test(sake::guests ddfound::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 記述はどの値でも (計画に渡すだけ)
#[flux_rs::spec(fn(&Ctx<Ddraw>, u32, DrawVersion, &SurfaceDesc) -> Result<Creatable, End>)]
fn creatable(ctx: &Ctx<'_, '_, Ddraw>, this: u32, version: DrawVersion, asked: &SurfaceDesc) -> Result<Creatable, End> {
    let sized = asked.flags & SIZED != 0;
    let screen = asked.flags & DDSD_CAPS != 0 && asked.caps.caps & DDSCAPS_PRIMARYSURFACE != 0;
    let mut wanted = Vec::new();
    if sized || screen {
        wanted.push(*asked);
    } else {
        for (width, height, _) in MODES {
            wanted.push(SurfaceDesc { flags: asked.flags | SIZED, width: *width, height: *height, ..*asked });
        }
    }
    let many = asked.flags & DDSD_PIXELFORMAT != 0 && asked.format.flags & DDPF_RGB != 0;
    let mut sizes = Vec::new();
    for desc in wanted.iter().rev() {
        let mut group = Vec::new();
        if many {
            for format in TRIED {
                let format = PixelFormat { size: asked.format.size, ..format };
                group.extend(offered(ctx, this, version, &SurfaceDesc { format, ..*desc })?);
            }
        } else {
            group.extend(offered(ctx, this, version, desc)?);
        }
        sizes.push(group);
    }
    Ok(Creatable { sizes, rounds: if many { FORMAT_ROUNDS } else { 1 }, round: 0, at: 0 })
}

/// 記述 `desc` で作れる面の記述。
///
/// # 契約
/// - 拒む: 画面の大きさが面にできないか、大きすぎる面なら `End`
/// - 後: CreateSurface の断る記述なら `None`。作れれば、作った面の記述。ビデオメモリの面の行の幅の欄は 0 で、テクスチャの段と、形式の大きさの欄があれば DDSD_FVF の旗は指定のまま @test(sake::guests ddsearch::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 記述はどの値でも (計画に渡すだけ)
#[flux_rs::spec(fn(&Ctx<Ddraw>, u32, DrawVersion, &SurfaceDesc) -> Result<Option<Vec<u8>>, End>)]
fn offered(ctx: &Ctx<'_, '_, Ddraw>, this: u32, version: DrawVersion, desc: &SurfaceDesc) -> Result<Option<Vec<u8>>, End> {
    let Ok(plan) = plan(version, desc, super::api::device(ctx.dll(), API_ENUM, this)?.exclusive) else { return Ok(None) };
    let plane = root_plane(ctx, &plan)?;
    let form: DescForm = version.surface().form();
    let made = Surface::new(Owner::borrowed(this), &plan, plane, None, version.surface());
    // 実機: DDSURFACEDESC でも、深度の面を DDSURFACEDESC2 のように形式で述べる。
    let described = describe(&made, 0, DescForm::Second);
    let placed = plan.body != Body::Screen && !made.is(DDSCAPS_VIDEOMEMORY);
    let pitch = if placed { described.pitch } else { 0 };
    let kept = if desc.format.size == 0 { DDSD_TEXTURESTAGE } else { DDSD_TEXTURESTAGE | DDSD_KEPT };
    Ok(Some(SurfaceDesc { size: form.size(), flags: described.flags | desc.flags & kept, pitch, ..described }.bytes_of(form)))
}

/// 呼び返しが戻った後。作った面の列挙で 0 ならそこで止めて DD_OK、さもなければ残りの面のうちまだある次の面を呼ぶ。
/// 実機: 作れる面の列挙は 0 でも止まらない (guest/ddlisted.golden)。
///
/// # 契約
/// - 拒む: 参照の数か区画が尽きれば `Limit`
/// - 後: 作った面の列挙で結果が 0 なら DD_OK、さもなければ残りの面で [`call_surface`] @test(sake::guests ddcaps::the_default_host_matches_windows) @test(sake::guests ddenumref::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`call_surface`] に従う @test(sake::guests ddenumref::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, Box<Walk>, u32) -> Result<Reply, End>)]
pub fn enum_surfaces_returned(ctx: &mut Ctx<'_, '_, Ddraw>, walk: Box<Walk>, result: u32) -> Result<Reply, End> {
    if result == 0 && matches!(walk.rest, Rest::Made(_)) {
        return Ok(Reply::Return(DD_OK));
    }
    call_surface(ctx, walk)
}

