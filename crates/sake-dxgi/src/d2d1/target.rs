//! 描画先 (ID2D1HwndRenderTarget と ID2D1BitmapRenderTarget) の作り方と、文脈 ([`super::context`]) も同じ、描画先の状態と、BeginDraw から EndDraw までの方法。
//!
//! 描画先は一つの装置 (外に見せない ID2D1Device) を持ち、その描画先と、それに合わせた描画先の作る物は同じ装置に属する。装置の違う
//! ブラシやビットマップで描くと D2DERR_WRONG_RESOURCE_DOMAIN になる。参照の数 (guest/d2dtarget.golden と d2dbrush.golden の
//! factory.refs) は、描画先が工場を二つ、装置が工場を一つ持つとしたものと同じ。

use sake_save::Save;
use super::D2d1;
use sake_d2d1_core::state::Modes;
use super::factory::PLAIN_STATE;
use super::form::Format;
use super::image::Image;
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
use sake_vector::real::Real;

mod drawing;
mod compatible;
pub(super) use drawing::{get_bitmap, surface, renew, begin_draw, flush, end_draw};
pub(super) use compatible::{render_properties, create_compatible_render_target};

/// D2DERR_RECREATE_TARGET。
pub(super) const RECREATE_TARGET: u32 = 0x8899_000C;

/// D2DERR_WRONG_RESOURCE_DOMAIN。
pub(super) const WRONG_DOMAIN: u32 = 0x8899_0015;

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
    /// DC の描画先。
    #[save(5)]
    Dc {
        /// 頼まれた描画先の種類 (D2D1_RENDER_TARGET_TYPE)。
        #[save(1)]
        kind: u32,
        /// 結び付けた DC。結び付けていなければ 0。
        #[save(2)]
        dc: u32,
        /// 結び付けた長方形の左上。
        #[save(3)]
        origin: [i32; 2],
        /// 描いた画素を持つビットマップのポインタ。結び付けていなければ 0。
        #[save(4)]
        bitmap: u32,
    },
}

impl Place {
    /// 描く先のビットマップのポインタ。
    ///
    /// # 契約
    /// - 後: 描く先の無い文脈と、画素をまだ移していない前の版の描画先の他は、画素を持つビットマップ @kani(d2d_places) @test(sake::guests d2dunset::the_default_host_matches_windows)
    pub(super) const fn bitmap(&self) -> Option<u32> {
        match self {
            Place::Window { bitmap: 0, .. } | Place::Dc { bitmap: 0, .. } | Place::Context => None,
            Place::Window { bitmap, .. } | Place::Dc { bitmap, .. } | Place::Bitmap(bitmap) | Place::Bound(bitmap) => Some(*bitmap),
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
    pub(super) const fn new(factory: u32, place: Place, (pixels, format): ([u32; 2], Format), dots: [Real; 2]) -> Target {
        let device_refs = Place::DEVICE_REFS;
        Target { factory, place, pixels, format, dots, state: State::new(PLAIN_STATE), scene: Scene::new(), queue: Queue::new(), modes: Modes::PLAIN, device_refs, params: 0, cached: 0 }
    }
}

/// 方法 `api` を呼んだ描画先 `this`。
pub(super) fn target<'c>(dll: &'c D2d1, api: &'static str, this: u32) -> Result<&'c Target, End> {
    match thing(dll, api, this)?.1 {
        Thing::Target(target) => Ok(target),
        Thing::Bitmap(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Radial(_) | Thing::Stops(_) | Thing::Shared(_) => Err(stranger(api)),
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
