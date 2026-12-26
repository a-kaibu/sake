//! 描画先 (ID2D1HwndRenderTarget と ID2D1BitmapRenderTarget) の作り方と、文脈 ([`super::context`]) も同じ、描画先の状態と、BeginDraw から EndDraw までの方法。
//!
//! 描画先は一つの装置 (外に見せない ID2D1Device) を持ち、その描画先と、それに合わせた描画先の作る物は同じ装置に属する。装置の違う
//! ブラシやビットマップで描くと D2DERR_WRONG_RESOURCE_DOMAIN になる。参照の数 (guest/d2dtarget.golden と d2dbrush.golden の
//! factory.refs) は、描画先が工場を二つ、装置が工場を一つ持つとしたものと同じ。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::D2d1;
use super::bitmap::Bitmap;
use sake_d2d1_core::state::Modes;
use super::device::Device;
use super::factory::{DPI, E_INVALIDARG, PLAIN_STATE, reals, refuse};
use super::form::{self, Extent, Format, LARGEST, TOO_LARGE, Wish};
use super::image::Image;
use super::object::{Object, Thing, create, given, hand_over, release, stranger, thing};
use super::queue::Queue;
use super::scene::{Fault, Scene, WRONG_STATE};
use super::state::write_tags;
use sake_d2d1_core::state::State;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::series::{Method, methods};
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Flags};
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake_vector::real::Real;

/// D2DERR_RECREATE_TARGET。
pub(super) const RECREATE_TARGET: u32 = 0x8899_000C;
/// D2DERR_WRONG_RESOURCE_DOMAIN。
pub(super) const WRONG_DOMAIN: u32 = 0x8899_0015;
/// HRESULT_FROM_WIN32(ERROR_INVALID_WINDOW_HANDLE)。
const INVALID_WINDOW: u32 = 0x8007_0578;
/// 合わせた描画先の選び方 (D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS) の全ての印。
const CHILD_OPTIONS: u32 = 1;

/// 描く先。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Place {
    /// ウィンドウ。
    #[save(1)]
    Window {
        /// 頼まれた描画先の種類 (D2D1_RENDER_TARGET_TYPE)。
        #[save(1)]
        kind: u32,
        /// ウィンドウの番号。
        #[save(2)]
        hwnd: u32,
        /// 大きさを変えるのに失敗して、描いた物を見せられないか。
        #[save(3)]
        lost: bool,
        /// 描いた画素を持つビットマップのポインタ。誤りの無い EndDraw がウィンドウへ見せる。前の版が保存した描画先は 0 で、画素を `inline` に持つ。
        #[save(5, absent = 0)]
        bitmap: u32,
        /// 前の版が保存した描画先の画素。[`surface`] がビットマップに移すので、他は読まない。
        #[save(4, absent = Image::empty())]
        inline: Image,
    },
    /// ビットマップのポインタ。
    #[save(2)]
    Bitmap(#[save(1)] u32),
    /// 装置の文脈。描く先は無い。
    #[save(3)]
    Context,
    /// 描く先のビットマップ (面のビットマップ) のある装置の文脈。
    #[save(4)]
    Bound(#[save(1)] u32),
}

impl Place {
    /// 描く先のビットマップのポインタ。
    ///
    /// # 契約
    /// - 後: 描く先の無い文脈と、画素をまだ移していない前の版の描画先の他は、画素を持つビットマップ @kani(d2d_places) @test(sake::guests d2dunset::the_default_host_matches_windows)
    pub(super) const fn bitmap(&self) -> Option<u32> {
        match self {
            Place::Window { bitmap: 0, .. } | Place::Context => None,
            Place::Window { bitmap, .. } | Place::Bitmap(bitmap) | Place::Bound(bitmap) => Some(*bitmap),
        }
    }

    /// 描画先の持つ、装置の参照の数。合わせた描画先でないものは、装置の上の全てで更に 2 を分け持つ ([`Place::shares_device`])。
    pub(super) const DEVICE_REFS: u32 = 3;

    /// 装置の上で一つでも生きていれば、装置の参照を 2 つ多く持つ描画先か。
    ///
    /// # 契約
    /// - 後: 合わせた描画先の他は `true` @kani(d2d_places) @test(sake::guests d2dnewiid::the_default_host_matches_windows)
    pub(super) const fn shares_device(&self) -> bool {
        !matches!(self, Place::Bitmap(_))
    }
}

/// 描画先。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Target {
    /// 作った工場のポインタ。
    #[save(1)]
    pub(super) factory: u32,
    /// 描く先。
    #[save(2)]
    pub(super) place: Place,
    /// 描く画素の幅と高さ。
    #[save(3)]
    pub(super) pixels: [u32; 2],
    /// 描く画素の形式。
    #[save(4)]
    pub(super) format: Format,
    /// 横と縦の一インチの点の数。
    #[save(5)]
    pub(super) dots: [Real; 2],
    /// 変換と滑らかさと印。
    #[save(6)]
    pub(super) state: State,
    /// 描く一枚の状態。
    #[save(7)]
    pub(super) scene: Scene,
    /// まだ画素にしていない命令。
    #[save(8)]
    pub(super) queue: Queue,
    /// 混ぜ方と長さの単位。
    #[save(9, absent = Modes::PLAIN)]
    pub(super) modes: Modes,
    /// 持っている装置の参照の数。数を持たずに保存した前の版の描画先は 1。
    #[save(10, absent = 1)]
    pub(super) device_refs: u32,
    /// SetTextRenderingParams の描画の設定 (無ければ 0)。参照を二つ持つ。
    #[save(11, absent = 0)]
    pub(super) params: u32,
    /// BeginDraw で使い始めた描画の設定 (無ければ 0)。別の設定で描き始めるまで参照を一つ持つ。
    #[save(12, absent = 0)]
    pub(super) cached: u32,
}

impl Target {
    /// 描画先が持つ描画の設定の参照を返す呼び出し。
    ///
    /// # 契約
    /// - 後: 設定の参照二つと、使い始めた設定の参照一つの Release @test(sake::guests d2dparams::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (並べるだけ)
    pub(super) fn returns(&self) -> Vec<Method> {
        let held = (self.params != 0).then(|| [Method::release(self.params), Method::release(self.params)]);
        let cached = (self.cached != 0).then(|| Method::release(self.cached));
        held.into_iter().flatten().chain(cached).collect()
    }
}

impl Target {
    /// 作った直後の描画先。
    ///
    /// # 契約
    /// - 後: 変換は単位行列、滑らかさと印は 0 で、描いている間でない @test(sake::guests d2dtarget::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    pub(super) const fn new(factory: u32, place: Place, (pixels, format): ([u32; 2], Format), dots: [Real; 2]) -> Target {
        let device_refs = Place::DEVICE_REFS;
        Target { factory, place, pixels, format, dots, state: State::new(PLAIN_STATE), scene: Scene::new(), queue: Queue::new(), modes: Modes::PLAIN, device_refs, params: 0, cached: 0 }
    }
}

/// 方法 `api` を呼んだ描画先 `this`。
pub(super) fn target<'c>(dll: &'c D2d1, api: &'static str, this: u32) -> Result<&'c Target, End> {
    match thing(dll, api, this)?.1 {
        Thing::Target(target) => Ok(target),
        Thing::Bitmap(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Stops(_) | Thing::Shared(_) => Err(stranger(api)),
    }
}

/// 方法 `api` を呼んだ描画先 `this` を変えるために借りる。
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32) -> Result<&mut Target, End>)]
pub(super) fn change<'c>(ctx: &'c mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<&'c mut Target, End> {
    match ctx.dll_mut().objects.kind_mut(this) {
        Some(Object::Owned(_, Thing::Target(target))) => Ok(target),
        _ => Err(stranger(api)),
    }
}

/// 物 `maker` と同じ装置の物 `made` を作り、ポインタを出力先 `out` に書く。
///
/// # 契約
/// - 拒む: 装置の物のポインタでなければ `NotObject`
/// - 後: 書ければ S_OK、触れられなければ access violation @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, Thing, Va) -> Result<Reply, End>)]
pub(super) fn keep(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, maker: u32, made: Thing, out: Va) -> Result<Reply, End> {
    let device = thing(ctx.dll(), api, maker)?.0;
    let addr = create(ctx, api, Object::Owned(device, made))?;
    Ok(Reply::after(ctx.write_or_raise(out, &addr.to_le_bytes())?, Reply::Return(S_OK)))
}

/// 番地 `from` の `N` 語。NULL なら `None`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 読めれば語の並び、触れられなければ access violation の答え @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Va) -> Result<Result<Option<[u32; N]>, Reply>, End>)]
pub(super) fn optional<const N: usize>(ctx: &mut Ctx<'_, '_, D2d1>, from: Va) -> Result<Result<Option<[u32; N]>, Reply>, End>
where
    [u32; N]: sake::win::abi::Layout,
{
    if from.get() == 0 { Ok(Ok(None)) } else { Ok(ctx.read_or_raise::<[u32; N]>(from)?.map(Some)) }
}

/// 番地 `from` の描画先の記述 (D2D1_RENDER_TARGET_PROPERTIES) の 7 語。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 読めれば語の並び、触れられなければ access violation の答え @test(sake::guests d2dstraight::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Va) -> Result<Result<[u32; _], Reply>, End>)]
pub(super) fn render_properties(ctx: &mut Ctx<'_, '_, D2d1>, from: Va) -> Result<Result<[u32; 7], Reply>, End> {
    ctx.read_or_raise::<[u32; 7]>(from)
}

/// ID2D1Factory::CreateHwndRenderTarget。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の番地か、測っていない形式か、画素を持てない大きさなら `End`
/// - 後: 描画先を作って S_OK。ウィンドウが無い誤り (ERROR_INVALID_WINDOW_HANDLE)、記述の番号か一インチの点の数の誤り (E_INVALIDARG)、形式の誤り ([`form::window_format`])、大き過ぎる誤り (D2DERR_EXCEEDS_MAX_BITMAP_SIZE) の順に調べる で、どれも NULL を書く @kani(d2d_window_targets) @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_hwnd_render_target(ctx: &mut Ctx<'_, '_, D2d1>, (this, properties, place, out): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Factory2::CreateHwndRenderTarget";
    super::factory::factory(ctx.dll(), API, this.0)?;
    given(API, &[properties, place, out])?;
    let [kind, code, alpha, across, down, usage, level] = match render_properties(ctx, properties)? {
        Ok(words) => words,
        Err(raised) => return Ok(raised),
    };
    let [hwnd, width, height, present] = match ctx.read_or_raise::<[u32; 4]>(place)? {
        Ok(words) => words,
        Err(raised) => return Ok(raised),
    };
    if super::needs::client_size(ctx, hwnd).is_none() {
        return refuse(ctx, API, out, INVALID_WINDOW);
    }
    let Some(dots) = form::dots(reals([across, down]), [DPI; 2]).filter(|_| form::known_window(kind, usage, level, present)) else {
        return refuse(ctx, API, out, E_INVALIDARG);
    };
    let format = match form::window_format(code, alpha).map_err(|case| unsupported(API, D2d1Case::from(case)))? {
        Ok(format) => format,
        Err(failure) => return refuse(ctx, API, out, failure),
    };
    let pixels = [width, height];
    if pixels.iter().any(|side| *side > LARGEST) {
        return refuse(ctx, API, out, TOO_LARGE);
    }
    let image = Image::new(pixels, format).ok_or(unsupported(API, D2d1Case::HugeImage))?;
    let device = create(ctx, API, Object::Device(Device::new(this.0, None)))?;
    let bitmap = create(ctx, API, Object::Owned(device, Thing::Bitmap(Bitmap::plain(image, dots))))?;
    let target = Target::new(this.0, Place::Window { kind, hwnd, lost: false, bitmap, inline: Image::empty() }, (pixels, format), dots);
    let addr = create(ctx, API, Object::Owned(device, Thing::Target(Box::new(target))))?;
    release(ctx, (ComObject(bitmap),))?;
    release(ctx, (ComObject(device),))?;
    Ok(Reply::after(ctx.write_or_raise(out, &addr.to_le_bytes())?, Reply::Return(S_OK)))
}

/// ID2D1RenderTarget::CreateCompatibleRenderTarget。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の出力先か、測っていない形式か、画素を持てない大きさなら `End`
/// - 後: 描画先と同じ装置の、新しいビットマップに描く描画先を作って S_OK。大きさは [`form::extent`]、形式は [`form::child_format`] で、知らない選び方は E_INVALIDARG。誤りなら NULL を書く @kani(d2d_child_formats) @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va, Va, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn create_compatible_render_target(ctx: &mut Ctx<'_, '_, D2d1>, (this, size, pixels, format, options, out): (ComObject, Va, Va, Va, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::CreateCompatibleRenderTarget";
    let parent = target(ctx.dll(), API, this.0)?;
    let (factory, held, held_pixels, [across, down]) = (parent.factory, parent.format, parent.pixels, parent.dots);
    if matches!(target(ctx.dll(), API, this.0)?.place, Place::Bound(_)) {
        return Err(unsupported(API, D2d1Case::UnmeasuredTarget));
    }
    given(API, &[out])?;
    let size = match optional::<2>(ctx, size)? {
        Ok(size) => size.map(reals),
        Err(raised) => return Ok(raised),
    };
    let pixels = match optional::<2>(ctx, pixels)? {
        Ok(pixels) => pixels,
        Err(raised) => return Ok(raised),
    };
    let [code, alpha] = match optional::<2>(ctx, format)? {
        Ok(format) => format.absent(Absent::Omitted, [0, 0]),
        Err(raised) => return Ok(raised),
    };
    if options.0 & !CHILD_OPTIONS != 0 {
        return refuse(ctx, API, out, E_INVALIDARG);
    }
    let format = match form::child_format(held, code, alpha).map_err(|case| unsupported(API, D2d1Case::from(case)))? {
        Ok(format) => format,
        Err(failure) => return refuse(ctx, API, out, failure),
    };
    let [wide, tall] = match size {
        Some(size) => size.map(Some),
        None => [None; 2],
    };
    let [width, height] = match pixels {
        Some(pixels) => pixels.map(Some),
        None => [None; 2],
    };
    let [held_width, held_height] = held_pixels;
    let sides = form::extent(Wish { dips: wide, pixels: width }, held_width, across)
        .and_then(|x| form::extent(Wish { dips: tall, pixels: height }, held_height, down).map(|y| [x, y]));
    let sides = match sides {
        Ok(sides) => sides,
        Err(failure) => return refuse(ctx, API, out, failure),
    };
    let (pixels, dots) = (sides.map(|side: Extent| side.pixels), sides.map(|side| side.dots));
    let image = Image::new(pixels, format).ok_or(unsupported(API, D2d1Case::HugeImage))?;
    let device = thing(ctx.dll(), API, this.0)?.0;
    let bitmap = Bitmap { image, scale: sides.map(|side| side.scale), dots };
    let bitmap = create(ctx, API, Object::Owned(device, Thing::Bitmap(bitmap)))?;
    let made = Target::new(factory, Place::Bitmap(bitmap), (pixels, format), dots);
    let addr = create(ctx, API, Object::Owned(device, Thing::Target(Box::new(made))))?;
    release(ctx, (ComObject(bitmap),))?;
    Ok(Reply::after(ctx.write_or_raise(out, &addr.to_le_bytes())?, Reply::Return(S_OK)))
}

/// ID2D1BitmapRenderTarget::GetBitmap。
///
/// # 契約
/// - 拒む: 合わせた描画先のポインタでないか、NULL の出力先なら `End`
/// - 後: 描く先のビットマップの参照を一つ増やしてポインタを書き、S_OK @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_bitmap(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1BitmapRenderTarget::GetBitmap";
    given(API, &[out])?;
    match target(ctx.dll(), API, this.0)?.place {
        Place::Bitmap(bitmap) => hand_over(ctx, API, bitmap, out, Reply::Return(S_OK)),
        Place::Window { .. } | Place::Context | Place::Bound(_) => Err(stranger(API)),
    }
}

/// ID2D1HwndRenderTarget::GetHwnd。
///
/// # 契約
/// - 拒む: ウィンドウの描画先のポインタでなければ `End`
/// - 後: ウィンドウの番号 @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_hwnd(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1HwndRenderTarget::GetHwnd";
    match target(ctx.dll(), API, this.0)?.place {
        Place::Window { hwnd, .. } => Ok(Reply::Return(hwnd)),
        Place::Bitmap(_) | Place::Context | Place::Bound(_) => Err(stranger(API)),
    }
}

/// ID2D1HwndRenderTarget::CheckWindowState。
///
/// # 契約
/// - 拒む: ウィンドウの描画先のポインタでなければ `End`
/// - 後: D2D1_WINDOW_STATE_NONE (0)。見えないウィンドウの答えは測っていないので `HiddenWindow` @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn check_window_state(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1HwndRenderTarget::CheckWindowState";
    let Place::Window { hwnd, .. } = target(ctx.dll(), API, this.0)?.place else { return Err(stranger(API)) };
    if super::needs::window_shown(ctx, hwnd) { Ok(Reply::Return(0)) } else { Err(unsupported(API, D2d1Case::HiddenWindow)) }
}

/// 描画先 `this` の描く先のビットマップ。前の版が保存したウィンドウの描画先は、画素をここでビットマップに移す。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `NotObject`
/// - 後: 描く先の無い文脈は `None`、他は画素を持つビットマップ。移した描画先はビットマップの参照を二つ持つ @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ビットマップを作る途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32) -> Result<Option<u32>, End>)]
pub(super) fn surface(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<Option<u32>, End> {
    let held = target(ctx.dll(), api, this)?;
    if !matches!(held.place, Place::Window { bitmap: 0, .. }) {
        return Ok(held.place.bitmap());
    }
    let dots = held.dots;
    let Place::Window { inline, .. } = &mut change(ctx, api, this)?.place else { return Err(stranger(api)) };
    let image = inline.take();
    attach(ctx, api, this, Bitmap::plain(image, dots))?;
    Ok(target(ctx.dll(), api, this)?.place.bitmap())
}

/// ウィンドウの描画先 `this` に、新しいビットマップ `made` を描く先として持たせ、元の描く先のポインタを返す。
///
/// # 契約
/// - 拒む: ウィンドウの描画先のポインタでなければ `NotObject`
/// - 後: 描画先は新しいビットマップの参照を二つ持つ。元のビットマップの参照は変わらない @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ビットマップを作る途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, Bitmap) -> Result<u32, End>)]
fn attach(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, made: Bitmap) -> Result<u32, End> {
    let device = thing(ctx.dll(), api, this)?.0;
    let made = create(ctx, api, Object::Owned(device, Thing::Bitmap(made)))?;
    ctx.dll_mut().objects.add_ref(made, stranger(api))?;
    let Place::Window { bitmap, .. } = &mut change(ctx, api, this)?.place else { return Err(stranger(api)) };
    Ok(core::mem::replace(bitmap, made))
}

/// ウィンドウの描画先 `this` の描く先を、新しいビットマップ `made` に替える。
///
/// # 契約
/// - 拒む: ウィンドウの描画先のポインタでなければ `NotObject`
/// - 後: 描画先は新しいビットマップの参照を二つ持ち、元のビットマップの参照を二つ返す @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ビットマップを作った後で、元の物を返す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, Bitmap) -> Result<(), End>)]
fn renew(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, made: Bitmap) -> Result<(), End> {
    surface(ctx, api, this)?;
    let old = attach(ctx, api, this, made)?;
    for _ in 0..2 {
        release(ctx, (ComObject(old),))?;
    }
    Ok(())
}

/// ID2D1HwndRenderTarget::Resize。
///
/// # 契約
/// - 拒む: ウィンドウの描画先のポインタでないか、NULL の番地か、画素を持てない大きさなら `End`
/// - 後: 画素の大きさを変えて S_OK。描いている間は D2DERR_WRONG_STATE。大き過ぎれば D2DERR_EXCEEDS_MAX_BITMAP_SIZE で、大きさは変わらず、次に大きさを変えられるまで EndDraw が D2DERR_RECREATE_TARGET を返す @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn resize(ctx: &mut Ctx<'_, '_, D2d1>, (this, size): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1HwndRenderTarget::Resize";
    given(API, &[size])?;
    let held = target(ctx.dll(), API, this.0)?;
    let (format, pixels, dots) = (held.format, held.pixels, held.dots);
    let drawing = held.scene.drawing();
    let asked = match ctx.read_or_raise::<[u32; 2]>(size)? {
        Ok(asked) => asked,
        Err(raised) => return Ok(raised),
    };
    let target = change(ctx, API, this.0)?;
    let Place::Window { lost, .. } = &mut target.place else { return Err(stranger(API)) };
    if drawing {
        return Ok(Reply::Return(WRONG_STATE));
    }
    if asked.iter().any(|side| *side > LARGEST) {
        *lost = true;
        return Ok(Reply::Return(TOO_LARGE));
    }
    *lost = false;
    if asked != pixels {
        let image = Image::new(asked, format).ok_or(unsupported(API, D2d1Case::HugeImage))?;
        target.pixels = asked;
        renew(ctx, API, this.0, Bitmap::plain(image, dots))?;
    }
    Ok(Reply::Return(S_OK))
}

/// ID2D1RenderTarget::BeginDraw。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 描いている間になる。もう描いている間なら D2DERR_WRONG_STATE を覚える @kani(d2d_first_error_ends_the_frame) @test(sake::guests d2dbegin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn begin_draw(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::BeginDraw";
    let target = change(ctx, API, this.0)?;
    target.scene.begin(target.state.tags);
    if target.params == 0 || target.params == target.cached {
        return Ok(Reply::Return(0));
    }
    let old = core::mem::replace(&mut target.cached, target.params);
    let calls = core::iter::once(Method::add_ref(target.params)).chain((old != 0).then(|| Method::release(old))).collect();
    methods(ctx, calls, 0)
}

/// ID2D1RenderTarget::Flush。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 溜めた命令を画素にし、覚えた誤りと、そのときの印を NULL でない出力先に書いて返し、誤りを忘れる。誤りを覚えていれば、残っている切り抜きを全て捨てる。誤りが無ければ S_OK と印の 0 @kani(d2d_first_error_ends_the_frame) @test(sake::guests d2dbegin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn flush(ctx: &mut Ctx<'_, '_, D2d1>, (this, first, second): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::Flush";
    super::draw::settle(ctx, API, this.0)?;
    let target = change(ctx, API, this.0)?;
    if target.scene.fault().is_some() {
        target.queue.abandon();
    }
    let Fault { code, tags } = target.scene.flush(target.state.tags);
    Ok(Reply::after(write_tags(ctx, [first, second], tags)?, Reply::Return(code)))
}

/// ID2D1RenderTarget::EndDraw。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、ウィンドウが無ければ `End`
/// - 後: 溜めた命令を画素にし、誤りが無ければウィンドウへ見せ、覚えた誤りと、そのときの印を NULL でない出力先に書いて返す。誤りが無ければ S_OK と印の 0、この一枚で積んだ切り抜きが残っていれば D2DERR_PUSH_POP_UNBALANCED で、切り抜きは次の一枚にも残る。その前に誤りを覚えていれば、残っている切り抜きを全て捨てる @kani(d2d_first_error_ends_the_frame) @test(sake::guests d2dbegin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ウィンドウへ見せた後で書く途中で止まる
/// - 順序: 見せてから印を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn end_draw(ctx: &mut Ctx<'_, '_, D2d1>, (this, first, second): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::EndDraw";
    super::draw::settle(ctx, API, this.0)?;
    let target = change(ctx, API, this.0)?;
    let drawing = target.scene.drawing();
    if target.scene.fault().is_some() {
        target.queue.abandon();
    }
    let Fault { code, tags } = target.scene.end(target.state.tags);
    let lost = matches!(target.place, Place::Window { lost: true, .. });
    let code = if lost && drawing && code == S_OK { RECREATE_TARGET } else { code };
    if drawing && code == S_OK {
        super::draw::present(ctx, API, this.0)?;
    }
    Ok(Reply::after(write_tags(ctx, [first, second], tags)?, Reply::Return(code)))
}

#[cfg(test)]
mod tests {
    use sake_save::{Save, read, write};
    use sake_vector::real::Real;

    use super::{Format, Image, PLAIN_STATE, Place, Queue, Scene, State, Target};

    /// 画素をビットマップに分ける前の版の、描く先。
    #[derive(Save)]
    enum OldPlace {
        #[save(1)]
        Window {
            #[save(1)]
            kind: u32,
            #[save(2)]
            hwnd: u32,
            #[save(3)]
            lost: bool,
            #[save(4)]
            image: Image,
        },
    }

    /// その版の描画先。
    #[derive(Save)]
    struct Old {
        #[save(1)]
        factory: u32,
        #[save(2)]
        place: OldPlace,
        #[save(3)]
        pixels: [u32; 2],
        #[save(4)]
        format: Format,
        #[save(5)]
        dots: [Real; 2],
        #[save(6)]
        state: State,
        #[save(7)]
        scene: Scene,
        #[save(8)]
        queue: Queue,
    }

    /// 前の版が保存したウィンドウの描画先は、画素を持ったまま開け、装置の参照は一つと数える。
    #[test]
    fn a_window_target_saved_before_opens() {
        let format = Format { code: 87, alpha: 1 };
        let image = Image::new([2, 1], format).expect("小さい画素");
        let place = OldPlace::Window { kind: 0, hwnd: 7, lost: false, image: image.clone() };
        let old = Old { factory: 3, place, pixels: [2, 1], format, dots: [Real::ONE; 2], state: State::new(PLAIN_STATE), scene: Scene::new(), queue: Queue::new() };
        let new: Target = read(&write(&old)).expect("前の版の保存");
        assert_eq!(new.place, Place::Window { kind: 0, hwnd: 7, lost: false, bitmap: 0, inline: image });
        assert_eq!((new.device_refs, new.place.bitmap()), (1, None));
    }
}
