//! Direct2D のオブジェクトの種類と状態、参照の数、IUnknown の方法。
//!
//! 工場の作った物は工場の参照を一つ、図形の集まりと変換した図形は元の図形の参照を (同じ図形でも並びの数だけ)、口は道の参照を一つ持ち、
//! 消えるときに返す (guest/d2dfact.golden の *.refs と *.release)。描画先の作った物は、作った描画先でなく、描画先の装置を持つ。

use sake_save::Save;
use super::layout;
use super::D2d1;
use super::bitmap::Bitmap;
use super::brush::{Linear, Solid, Stops};
use super::device::Device;
use super::figure::Outline;
use sake_d2d1_core::interfaces::{Class, Face, Wanted, wanted};
use super::needs;
use super::path::Path;
use super::stroke::Stroke;
use super::surface::{SURFACE_REFS, Shared};
use super::target::{Place, Target};
use super::vtables;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::series::{Method, methods};
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use sake_d3d11_core::lives::Id;
use sake::win::ole32::com::{Interface, S_OK};
use sake::win::ole32::shared::Dropped;
use sake_vector::real::Real;

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;

/// 図形の集まり。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Group {
    /// 塗り方 (D2D1_FILL_MODE)。
    #[save(1)]
    pub(super) mode: u32,
    /// 元の図形のポインタ。
    #[save(2)]
    pub(super) sources: Vec<u32>,
}

/// 工場の作った物の種類と状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Body {
    /// 長方形 (左、上、右、下)。
    #[save(1)]
    Rectangle(#[save(1)] [Real; 4]),
    /// 角の丸い長方形 (長方形と、横と縦の半径)。
    #[save(2)]
    Rounded(#[save(1)] [Real; 6]),
    /// 楕円 (中心と、横と縦の半径)。
    #[save(3)]
    Ellipse(#[save(1)] [Real; 4]),
    /// 図形の集まり。
    #[save(4)]
    Group(#[save(1)] Group),
    /// 変換した図形: 元の図形のポインタと行列。
    #[save(5)]
    Transformed(#[save(1)] u32, #[save(2)] [Real; 6]),
    /// 道と、口が受けた輪郭。
    #[save(6)]
    Path(#[save(1)] Path, #[save(2)] Outline),
    /// 線の書式。
    #[save(7)]
    Stroke(#[save(1)] Stroke),
    /// 描画の状態 (D2D1_DRAWING_STATE_DESCRIPTION の 12 語) と、持つ描画の設定 (無ければ 0)。設定の参照を一つ持つ。
    #[save(8)]
    Block(#[save(1)] [u32; 12], #[save(2, absent = 0)] u32),
}

/// オブジェクト。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Object {
    /// 工場。
    #[save(1)]
    Factory,
    /// 工場 (ポインタ) の作った物。
    #[save(2)]
    Made(#[save(1)] u32, #[save(2)] Body),
    /// 道 (ポインタ) の口。
    #[save(3)]
    Sink(#[save(1)] u32),
    /// 装置。描画先の作る物が同じ装置の物かを決める。
    #[save(4)]
    Device(#[save(1)] Device),
    /// 装置 (ポインタ) に属する物。
    #[save(5)]
    Owned(#[save(1)] u32, #[save(2)] Thing),
    /// レイアウトを描く間だけ生きる描き手。描画先とブラシのポインタと、画素に揃えないか。
    #[save(6)]
    Renderer(#[save(1)] layout::Painter),
}

/// 描画先と、描画先の作った物の種類と状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Thing {
    /// 描画先。
    #[save(1)]
    Target(#[save(1)] Box<Target>),
    /// ビットマップ。
    #[save(2)]
    Bitmap(#[save(1)] Bitmap),
    /// 単色のブラシ。
    #[save(3)]
    Solid(#[save(1)] Solid),
    /// 線形グラデーションのブラシ。
    #[save(4)]
    Linear(#[save(1)] Linear),
    /// 色の並び。
    #[save(5)]
    Stops(#[save(1)] Stops),
    /// DXGI の面のビットマップ。
    #[save(6)]
    Shared(#[save(1)] Shared),
}

impl Thing {
    /// 照会に答える種類。
    ///
    /// # 契約
    /// - 後: 物の種類。描画先は描く先で決まる @test(sake::guests d2dtarget::the_default_host_matches_windows)
    const fn class(&self) -> Class {
        match self {
            Thing::Target(target) => match target.place {
                Place::Window { .. } => Class::WindowTarget,
                Place::Bitmap(_) => Class::BitmapTarget,
                Place::Context | Place::Bound(_) => Class::Context,
            },
            Thing::Bitmap(_) | Thing::Shared(_) => Class::Bitmap,
            Thing::Solid(_) => Class::Solid,
            Thing::Linear(_) => Class::Linear,
            Thing::Stops(_) => Class::Stops,
        }
    }

    /// 属する装置の参照を幾つ持つか。
    ///
    /// # 契約
    /// - 後: 描画先は持っている数、他は 1 @kani(d2d_places) @test(sake::guests d2dunset::the_default_host_matches_windows)
    fn device_refs(&self) -> usize {
        match self {
            Thing::Target(target) => sake::guest::host_len(target.device_refs),
            Thing::Bitmap(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Stops(_) | Thing::Shared(_) => 1,
        }
    }

    /// 装置の他に、参照を一つずつ持つオブジェクトのポインタ。
    ///
    /// # 契約
    /// - 後: 描画先は工場を二つと、描く先のビットマップを二つ (文脈の描く先は一つ)。線形グラデーションは色の並び @kani(d2d_device_objects_hold_their_parts) @test(sake::guests d2dtarget::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    fn holds(&self) -> Vec<u32> {
        match self {
            Thing::Target(target) => match (&target.place, target.place.bitmap()) {
                (Place::Bound(bitmap), _) => vec![target.factory, target.factory, *bitmap],
                (_, Some(bitmap)) => vec![target.factory, target.factory, bitmap, bitmap],
                (_, None) => vec![target.factory; 2],
            },
            Thing::Linear(linear) => vec![linear.stops],
            Thing::Bitmap(_) | Thing::Solid(_) | Thing::Stops(_) | Thing::Shared(_) => Vec::new(),
        }
    }
}

impl Group {
    /// 並びの `at` 番目の図形のポインタ。
    ///
    /// # 契約
    /// - 拒む: 並びの後なら `None`
    /// - 後: 並びの図形のポインタ @kani(d2d_group_sources)
    ///
    /// 篩型で絞らない: 番号はどの値でも (並びの後は `None`)
    pub(super) fn source(&self, at: u32) -> Option<u32> {
        usize::try_from(at).ok().and_then(|at| self.sources.get(at)).copied()
    }
}

impl Body {
    /// 照会に答える種類。
    ///
    /// # 契約
    /// - 後: 物の種類 @test(sake::guests d2dfact::the_default_host_matches_windows)
    const fn class(&self) -> Class {
        match self {
            Body::Rectangle(_) => Class::Rectangle,
            Body::Rounded(_) => Class::Rounded,
            Body::Ellipse(_) => Class::Ellipse,
            Body::Group(_) => Class::Group,
            Body::Transformed(..) => Class::Transformed,
            Body::Path(..) => Class::Path,
            Body::Stroke(_) => Class::Stroke,
            Body::Block(..) => Class::Block,
        }
    }

    /// 図形 (ID2D1Geometry) か。
    ///
    /// # 契約
    /// - 後: 線の書式と描画の状態の他は `true` @kani(d2d_geometries_are_told_apart)
    pub(super) const fn is_geometry(&self) -> bool {
        match self {
            Body::Rectangle(_) | Body::Rounded(_) | Body::Ellipse(_) | Body::Group(_) | Body::Transformed(..) | Body::Path(..) => true,
            Body::Stroke(_) | Body::Block(..) => false,
        }
    }
}

impl Object {
    /// 照会に答える種類。
    ///
    /// # 契約
    /// - 後: オブジェクトの種類 @test(sake::guests d2dfact::the_default_host_matches_windows)
    const fn class(&self) -> Class {
        match self {
            Object::Factory => Class::Factory,
            Object::Made(_, body) => body.class(),
            Object::Sink(_) => Class::Sink,
            Object::Device(_) => Class::Device,
            Object::Owned(_, thing) => thing.class(),
            Object::Renderer(_) => Class::Renderer,
        }
    }

    /// 参照を持つ dxgi のオブジェクトと、持つ参照の数。
    ///
    /// # 契約
    /// - 後: 装置は元にした Direct3D 11 の装置を一つ、面のビットマップは面の資源を [`SURFACE_REFS`] つ。他の物は `None` @kani(d2d_objects_hold_their_parts) @test(sake::guests d2ddevice::the_default_host_matches_windows) @test(sake::guests d2dsurface::the_default_host_matches_windows)
    pub(super) fn outside(&self) -> Option<(Id, u32)> {
        match self {
            Object::Device(device) => device.source.map(|source| (source, 1)),
            Object::Owned(_, Thing::Shared(shared)) => Some((shared.surface, SURFACE_REFS)),
            Object::Factory | Object::Made(..) | Object::Sink(_) | Object::Owned(..) | Object::Renderer(_) => None,
        }
    }

    /// 消えるときに参照を返すゲストのオブジェクトの呼び出し。
    ///
    /// # 契約
    /// - 後: 描画先は [`Target::returns`]、描画の設定を持つ描画の状態は設定の Release、他は無し @test(sake::guests d2dparams::the_default_host_matches_windows) @test(sake::guests d2dstateparams::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの物でも (並べるだけ)
    fn returns(&self) -> Vec<Method> {
        match self {
            Object::Owned(_, Thing::Target(target)) => target.returns(),
            Object::Made(_, Body::Block(_, params)) if *params != 0 => vec![Method::release(*params)],
            Object::Factory | Object::Made(..) | Object::Sink(_) | Object::Device(_) | Object::Owned(..) | Object::Renderer(_) => Vec::new(),
        }
    }

    /// 装置の参照を分け持つ描画先なら、その装置。分け持つ 2 を自分の数に入れて保存した前の版の描画先は含めない。
    ///
    /// # 契約
    /// - 後: [`Place::shares_device`] の描画先で、持つ装置の参照が [`Place::DEVICE_REFS`] のものの装置 @test(sake::guests d2dnewiid::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    fn shares(&self) -> Option<u32> {
        match self {
            Object::Owned(device, Thing::Target(target)) => (target.place.shares_device() && target.device_refs == Place::DEVICE_REFS).then_some(*device),
            Object::Factory | Object::Made(..) | Object::Sink(_) | Object::Device(_) | Object::Owned(..) | Object::Renderer(_) => None,
        }
    }

    /// 参照を一つずつ持つオブジェクトのポインタ (持つ参照の数だけ並ぶ)。
    ///
    /// # 契約
    /// - 後: 工場の作った物は工場、続けて元の図形を並びの順に。口は道、装置は工場、装置の物は装置と [`Thing::holds`] @kani(d2d_factory_objects_hold_their_parts) @kani(d2d_objects_hold_their_parts) @test(sake::guests d2dfact::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    pub(super) fn holds(&self) -> Vec<u32> {
        match self {
            Object::Factory | Object::Renderer(_) => Vec::new(),
            Object::Sink(held) | Object::Device(Device { factory: held, .. }) => vec![*held],
            Object::Owned(device, thing) => {
                let mut held = vec![*device; thing.device_refs()];
                held.extend(thing.holds());
                held
            }
            Object::Made(factory, Body::Group(group)) => core::iter::once(*factory).chain(group.sources.iter().copied()).collect(),
            Object::Made(factory, Body::Transformed(source, _)) => vec![*factory, *source],
            Object::Made(factory, Body::Rectangle(_) | Body::Rounded(_) | Body::Ellipse(_) | Body::Path(..) | Body::Stroke(_) | Body::Block(..)) => vec![*factory],
        }
    }
}

/// 装置の上で合わせた描画先でないものが生きている間、まとめて多く持つ装置の参照の数 (guest/d2dnewiid.golden の device.after)。
const SHARED_DEVICE_REFS: usize = 2;

/// 種類 `class` のポインタ `face` の仮想関数の表。
///
/// # 契約
/// - 後: 種類の表。工場と描画先の別のポインタは、その面の表 @test(sake::guests d2dfact::the_default_host_matches_windows)
const fn interface(class: Class, face: Face) -> &'static Interface {
    match (face, class) {
        (Face::Multithread, _) => &vtables::ID2D1MULTITHREAD,
        (Face::Main, Class::Factory) => &vtables::ID2D1FACTORY2,
        (Face::Main, Class::Rectangle) => &vtables::ID2D1RECTANGLEGEOMETRY,
        (Face::Main, Class::Rounded) => &vtables::ID2D1ROUNDEDRECTANGLEGEOMETRY,
        (Face::Main, Class::Ellipse) => &vtables::ID2D1ELLIPSEGEOMETRY,
        (Face::Main, Class::Group) => &vtables::ID2D1GEOMETRYGROUP,
        (Face::Main, Class::Transformed) => &vtables::ID2D1TRANSFORMEDGEOMETRY,
        (Face::Main, Class::Path) => &vtables::ID2D1PATHGEOMETRY1,
        (Face::Main, Class::Sink) => &vtables::ID2D1GEOMETRYSINK,
        (Face::Main, Class::Stroke) => &vtables::ID2D1STROKESTYLE1,
        (Face::Context, _) | (Face::Main, Class::Context) => &vtables::ID2D1DEVICECONTEXT,
        (Face::Interop, _) => &vtables::ID2D1GDIINTEROPRENDERTARGET,
        (Face::Main, Class::Block) => &vtables::ID2D1DRAWINGSTATEBLOCK1,
        (Face::Main, Class::Device) => &vtables::ID2D1DEVICE,
        (Face::Main, Class::WindowTarget) => &vtables::ID2D1HWNDRENDERTARGET,
        (Face::Main, Class::BitmapTarget) => &vtables::ID2D1BITMAPRENDERTARGET,
        (Face::Main, Class::Bitmap) => &vtables::ID2D1BITMAP,
        (Face::Main, Class::Solid) => &vtables::ID2D1SOLIDCOLORBRUSH,
        (Face::Main, Class::Linear) => &vtables::ID2D1LINEARGRADIENTBRUSH,
        (Face::Main, Class::Stops) => &vtables::ID2D1GRADIENTSTOPCOLLECTION,
        (Face::Main, Class::Renderer) => &vtables::IDWRITETEXTRENDERER,
    }
}

/// 方法 `api` を、その方法を持つオブジェクトでないポインタで呼んだ終わり。
pub(super) fn stranger(api: &'static str) -> End {
    unsupported(api, D2d1Case::NotObject)
}

/// 方法 `api` のポインタの引数 `pointers` に NULL が無いことを確かめる。
pub(super) fn given(api: &'static str, pointers: &[Va]) -> Result<(), End> {
    if pointers.iter().any(|pointer| pointer.get() == 0) { Err(unsupported(api, D2d1Case::NullPointer)) } else { Ok(()) }
}

/// 方法 `api` を呼んだ `this` の、工場の作った物の状態。
pub(super) fn made<'c>(dll: &'c D2d1, api: &'static str, this: u32) -> Result<(u32, &'c Body), End> {
    match dll.objects.kind_ref(this) {
        Some(Object::Made(factory, body)) => Ok((*factory, body)),
        Some(Object::Factory | Object::Sink(_) | Object::Device(_) | Object::Owned(..) | Object::Renderer(_)) | None => Err(stranger(api)),
    }
}

/// 方法 `api` を呼んだ `this` の、属する装置と、装置の物の状態。
pub(super) fn thing<'c>(dll: &'c D2d1, api: &'static str, this: u32) -> Result<(u32, &'c Thing), End> {
    match dll.objects.kind_ref(this) {
        Some(Object::Owned(device, thing)) => Ok((*device, thing)),
        Some(Object::Factory | Object::Made(..) | Object::Sink(_) | Object::Device(_) | Object::Renderer(_)) | None => Err(stranger(api)),
    }
}

/// 方法 `api` を呼んだ `this` を作った工場。
///
/// # 契約
/// - 拒む: 工場の作った物か装置の物のポインタでなければ `NotObject`
/// - 後: 工場のポインタ。装置の物は装置の工場 @test(sake::guests d2dbrush::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
pub(super) fn maker(dll: &D2d1, api: &'static str, this: u32) -> Result<u32, End> {
    let owner = match dll.objects.kind_ref(this) {
        Some(Object::Owned(device, _)) => dll.objects.kind_ref(*device),
        held => held,
    };
    match owner {
        Some(Object::Made(factory, _) | Object::Device(Device { factory, .. })) => Ok(*factory),
        Some(Object::Factory | Object::Sink(_) | Object::Owned(..) | Object::Renderer(_)) | None => Err(stranger(api)),
    }
}

/// 参照 1 の新しいオブジェクト `object` を作り、それが持つ参照を増やす。
///
/// # 契約
/// - 拒む: 区画を作れないか、参照の数があふれれば `End`
/// - 後: 新しいオブジェクトのポインタ @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やす途中で止まる
///
/// 篩型で絞らない: 返す番地は確保した区画のどれでも
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, Object) -> Result<u32, End>)]
pub(super) fn create(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, object: Object) -> Result<u32, End> {
    let shared = object.shares().filter(|&device| !ctx.dll().objects.any(|other| other.shares() == Some(device)));
    for held in object.holds().into_iter().chain(shared.into_iter().flat_map(|device| [device; SHARED_DEVICE_REFS])) {
        ctx.dll_mut().objects.add_ref(held, stranger(api))?;
    }
    let addr = ctx.com_object(interface(object.class(), Face::Main))?;
    ctx.dll_mut().objects.insert(Face::Main, addr, object);
    Ok(addr)
}

/// `this` の参照を一つ増やして、出力先 `out` に書く。
///
/// # 契約
/// - 拒む: オブジェクトのポインタでなければ `NotObject`
/// - 後: 書ければ `reply`、触れられなければ access violation @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, Va, Reply) -> Result<Reply, End>)]
pub(super) fn hand_over(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, out: Va, reply: Reply) -> Result<Reply, End> {
    ctx.dll_mut().objects.add_ref(this, stranger(api))?;
    Ok(Reply::after(ctx.write_or_raise(out, &this.to_le_bytes())?, reply))
}

/// `this` のオブジェクトの、IID `iid` に答えるポインタ (無ければ作る)。参照の数は変えない。
///
/// # 契約
/// - 拒む: オブジェクトのポインタでなければ `NotObject`、測っていない IID は `UnmeasuredInterface`
/// - 後: 答えないインターフェイスなら `None`、答えるなら面ごとに決まった一つのポインタ @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面の区画を作る途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, [u8; 16]) -> Result<Option<u32>, End>)]
pub(super) fn answering(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, iid: [u8; 16]) -> Result<Option<u32>, End> {
    let class = ctx.dll().objects.kind_ref(this).ok_or(stranger(api))?.class();
    let face = match wanted(class, iid).map_err(|what| unsupported(api, D2d1Case::from(what)))? {
        Wanted::Refused => return Ok(None),
        Wanted::Face(face) => face,
    };
    if let Some(known) = ctx.dll().objects.face(this, face) {
        return Ok(Some(known));
    }
    let addr = ctx.com_object(interface(class, face))?;
    ctx.dll_mut().objects.add_face(ComObject(this), face, addr)?;
    Ok(Some(addr))
}

/// 照会の引数の IID。出力先が NULL でないことも確かめる。
///
/// # 契約
/// - 拒む: NULL の IID か出力先なら `NullPointer`
/// - 後: IID。触れられなければ access violation の答え @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, Va, Va) -> Result<Result<[u8; 16], Reply>, End>)]
pub(super) fn wanted_iid(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, iid: Va, out: Va) -> Result<Result<[u8; 16], Reply>, End> {
    given(api, &[iid, out])?;
    ctx.read_or_raise::<[u8; 16]>(iid)
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: Direct2D のオブジェクトでないポインタ、NULL の IID か出力先、測っていない IID なら `End`
/// - 後: 答える IID なら、ポインタを書き、参照を一つ増やして S_OK。答えない IID は出力先を変えずに E_NOINTERFACE @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面の区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface(ctx: &mut Ctx<'_, '_, D2d1>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Resource::QueryInterface";
    let iid = match wanted_iid(ctx, API, iid, out)? {
        Ok(iid) => iid,
        Err(raised) => return Ok(raised),
    };
    match answering(ctx, API, this.0, iid)? {
        Some(addr) => hand_over(ctx, API, addr, out, Reply::Return(S_OK)),
        None => Ok(Reply::Return(E_NOINTERFACE)),
    }
}

/// IUnknown::AddRef。
///
/// # 契約
/// - 拒む: Direct2D のオブジェクトでないポインタなら `End`。数があふれれば `Limit`
/// - 後: 参照を一つ増やし、増やした後の数 @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll_mut().objects.add_ref(this.0, stranger("ID2D1Resource::AddRef")).map(Reply::Return)
}

/// IUnknown::Release。
///
/// # 契約
/// - 拒む: Direct2D のオブジェクトでないポインタなら `End`
/// - 後: 参照を一つ減らし、減らした後の数。0 になったオブジェクトは、持っていた参照を返して消える。最後のエラーは変えない @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを忘れた後で区画を空ける途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1Resource::Release";
    let mut calls = Vec::new();
    let left = match drop_one(ctx, API, this.0, &mut calls)? {
        Ok(left) => return Ok(Reply::Return(left)),
        Err(held) => held,
    };
    let mut returned = left;
    while let Some(held) = returned.pop() {
        if let Err(more) = drop_one(ctx, API, held, &mut calls)? {
            returned.extend(more);
        }
    }
    methods(ctx, calls, 0)
}

/// `this` の参照を一つ減らす。
///
/// # 契約
/// - 拒む: オブジェクトのポインタでなければ `NotObject`
/// - 後: 残りの数。最後だったなら、オブジェクトの区画を空け、持っていた参照の並び @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを忘れた後で区画を空ける途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, &mut Vec<Method>) -> Result<Result<u32, Vec<u32>>, End>)]
fn drop_one(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, calls: &mut Vec<Method>) -> Result<Result<u32, Vec<u32>>, End> {
    let object = ctx.dll().objects.kind_ref(this).ok_or(stranger(api))?;
    let mut held = object.holds();
    let shares = object.shares();
    let outside = object.outside();
    let returns = object.returns();
    match ctx.dll_mut().objects.release(this).ok_or(stranger(api))? {
        Dropped::Left(left) => Ok(Ok(left)),
        Dropped::Last(faces) => {
            if let Some(device) = shares.filter(|&device| !ctx.dll().objects.any(|other| other.shares() == Some(device))) {
                held.extend([device; SHARED_DEVICE_REFS]);
            }
            calls.extend(returns);
            for face in faces {
                ctx.free_com_object(face)?;
            }
            if let Some((source, refs)) = outside {
                for _ in 0..refs {
                    needs::return_reference(ctx, source)?;
                }
            }
            Ok(Err(held))
        }
    }
}
