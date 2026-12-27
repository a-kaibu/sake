//! 描画先 (ID2D1HwndRenderTarget と ID2D1BitmapRenderTarget) の作り方と、文脈 ([`super::context`]) も同じ、描画先の状態と、BeginDraw から EndDraw までの方法。
//!
//! 描画先は一つの装置 (外に見せない ID2D1Device) を持ち、その描画先と、それに合わせた描画先の作る物は同じ装置に属する。装置の違う
//! ブラシやビットマップで描くと D2DERR_WRONG_RESOURCE_DOMAIN になる。参照の数 (guest/d2dtarget.golden と d2dbrush.golden の
//! factory.refs) は、描画先が工場を二つ、装置が工場を一つ持つとしたものと同じ。

use sake_d2d1_core::query::Controls;
use sake_save::Save;
use super::D2d1;
use sake_d2d1_core::state::Modes;
use super::factory::PLAIN_STATE;
use super::form::Format;
use super::object::{Object, Thing, create, stranger, thing};
use super::queue::Queue;
use super::scene::Scene;
use sake_d2d1_core::state::State;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::series::Method;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake_vector::image::Area;
use sake_vector::real::Real;

mod drawing;
mod compatible;
pub(super) use drawing::{get_bitmap, renew, begin_draw, flush, end_draw};
pub(super) use compatible::{render_properties, create_compatible_render_target};

/// D2DERR_RECREATE_TARGET。
pub(super) const RECREATE_TARGET: u32 = 0x8899_000C;

/// D2DERR_WRONG_RESOURCE_DOMAIN。
pub(super) const WRONG_DOMAIN: u32 = 0x8899_0015;

/// 描く先。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Place {
    /// ウィンドウ。
    Window {
        /// 頼まれた描画先の種類 (D2D1_RENDER_TARGET_TYPE)。
        kind: u32,
        /// ウィンドウの番号。
        hwnd: u32,
        /// 大きさを変えるのに失敗して、描いた物を見せられないか。
        lost: bool,
        /// 描いた画素を持つビットマップのポインタ。誤りの無い EndDraw がウィンドウへ見せる。
        bitmap: u32,
    },
    /// ビットマップのポインタ。
    Bitmap(u32),
    /// 装置の文脈。描く先は無い。
    Context,
    /// 描く先のビットマップ (面のビットマップ) のある装置の文脈。
    Bound(u32),
    /// WIC のビットマップの描画先。
    Wic {
        /// 頼まれた描画先の種類 (D2D1_RENDER_TARGET_TYPE)。
        kind: u32,
        /// WIC のビットマップ (参照を一つ持つ)。
        source: u32,
        /// 描いた画素を持つビットマップのポインタ。
        bitmap: u32,
        /// 描いている間に持つロック。
        held: Option<sake_d2d1_core::wictarget::Held>,
    },
    /// DC の描画先。
    Dc {
        /// 頼まれた描画先の種類 (D2D1_RENDER_TARGET_TYPE)。
        kind: u32,
        /// 結び付けた DC。結び付けていなければ 0。
        dc: u32,
        /// 結び付けた長方形の左上。
        origin: [i32; 2],
        /// 描いた画素を持つビットマップのポインタ。結び付けていなければ 0。
        bitmap: u32,
    },
}

impl Place {
    /// 描く先のビットマップのポインタ。
    ///
    /// # 契約
    /// - 後: 描く先の無い文脈と、結び付けていない DC の描画先の他は、画素を持つビットマップ @kani(d2d_places) @test(sake::guests d2dunset::the_default_host_matches_windows)
    pub(super) const fn bitmap(&self) -> Option<u32> {
        match self {
            Place::Dc { bitmap: 0, .. } | Place::Context => None,
            Place::Window { bitmap, .. } | Place::Dc { bitmap, .. } | Place::Wic { bitmap, .. } | Place::Bitmap(bitmap) | Place::Bound(bitmap) => Some(*bitmap),
        }
    }

    /// 描画先の持つ、装置の参照の数。合わせた描画先でないものは、装置の上の全てで更に 2 を分け持つ ([`Place::shares_device`])。
    pub(super) const DEVICE_REFS: usize = 3;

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
    pub(super) factory: u32,
    /// 描く先。
    pub(super) place: Place,
    /// 描く画素の幅と高さ。
    pub(super) pixels: [u32; 2],
    /// 描く画素の形式。
    pub(super) format: Format,
    /// 横と縦の一インチの点の数。
    pub(super) dots: [Real; 2],
    /// 変換と滑らかさと印。
    pub(super) state: State,
    /// 描く一枚の状態。
    pub(super) scene: Scene,
    /// まだ画素にしていない命令。
    pub(super) queue: Queue,
    /// 混ぜ方と長さの単位。
    pub(super) modes: Modes,
    /// SetRenderingControls の描き方。
    pub(super) controls: Controls,
    /// SetTextRenderingParams の描画の設定 (無ければ 0)。参照を二つ持つ。
    pub(super) params: u32,
    /// BeginDraw で使い始めた描画の設定 (無ければ 0)。別の設定で描き始めるまで参照を一つ持つ。
    pub(super) cached: u32,
    /// Flush か EndDraw まで持つレイヤーの参照。積むたびに同じポインタが二つ並ぶ。
    pub(super) held: Vec<u32>,
    /// 参照を持つ間に積んだレイヤーと、その中身を描いた画素の範囲。
    pub(super) layers: Vec<(u32, Area)>,
}

impl Target {
    /// 描画先が持つ描画の設定の参照を返す呼び出し。
    ///
    /// # 契約
    /// - 後: 設定の参照二つと、使い始めた設定の参照一つと、WIC のビットマップとロックの参照と、持つレイヤーの参照の Release @test(sake::guests d2dparams::the_default_host_matches_windows) @test(sake::guests d2dwictarget::the_default_host_matches_windows)
    pub(super) fn returns(&self) -> Vec<Method> {
        let held = (self.params != 0).then(|| [Method::release(self.params), Method::release(self.params)]);
        let cached = (self.cached != 0).then(|| Method::release(self.cached));
        let wic = match self.place {
            Place::Wic { source, held, .. } => {
                let lock = held.map(|held| [Method::release(held.lock), Method::release(held.lock)]);
                lock.into_iter().flatten().chain(Some(Method::release(source))).collect()
            }
            Place::Window { .. } | Place::Bitmap(_) | Place::Context | Place::Bound(_) | Place::Dc { .. } => Vec::new(),
        };
        let layers = self.held.iter().map(|&layer| Method::release(layer));
        held.into_iter().flatten().chain(cached).chain(wic).chain(layers).collect()
    }
}

impl Target {
    /// 作った直後の描画先。
    ///
    /// # 契約
    /// - 後: 変換は単位行列、滑らかさと印は 0 で、描いている間でない @test(sake::guests d2dtarget::the_default_host_matches_windows)
    pub(super) const fn new(factory: u32, place: Place, (pixels, format): ([u32; 2], Format), dots: [Real; 2]) -> Target {
        Target { factory, place, pixels, format, dots, state: State::new(PLAIN_STATE), scene: Scene::new(), queue: Queue::new(), modes: Modes::PLAIN, controls: Controls::FIRST, params: 0, cached: 0, held: Vec::new(), layers: Vec::new() }
    }
}

/// 方法 `api` を呼んだ描画先 `this`。
pub(super) fn target<'c>(dll: &'c D2d1, api: &'static str, this: u32) -> Result<&'c Target, End> {
    match thing(dll, api, this)?.1 {
        Thing::Target(target) => Ok(target),
        Thing::Bitmap(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Radial(_) | Thing::BitmapBrush(_) | Thing::Stops(_) | Thing::Shared(_) | Thing::Layer(_) => Err(stranger(api)),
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
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Va) -> Result<Result<Option<[u32; N]>, Reply>, End>)]
pub(super) fn optional<const N: usize>(ctx: &mut Ctx<'_, '_, D2d1>, from: Va) -> Result<Result<Option<[u32; N]>, Reply>, End>
where
    [u32; N]: sake::win::abi::Layout,
{
    if from.get() == 0 { Ok(Ok(None)) } else { Ok(ctx.read_or_raise::<[u32; N]>(from)?.map(Some)) }
}
