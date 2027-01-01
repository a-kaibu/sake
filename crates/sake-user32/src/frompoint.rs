//! 画面の点のウィンドウ (user32 の `WindowFromPoint`)。探し方は [`sake_user32_core::frompoint`]。
//!
//! Windows 実機 (808、guest/frompt.golden) で測った:
//! - 点の下の、見えて使えるウィンドウを前から、子を親より先に探す。隠れた子と使えない子は飛ばす。
//! - 見つけたウィンドウが呼んだスレッドのものなら、画面の点を lParam にした WM_NCHITTEST を送る。答えが HTTRANSPARENT なら次の
//!   ウィンドウへ移り、他の答え (HTNOWHERE・HTERROR も) ならそのウィンドウを返す。別のスレッドのウィンドウには何も送らずに返す。
//!   透かした子の次は、点の下の次の兄弟 (guest/frompoint.golden)、無ければ親 (guest/formstay.golden、CI の Windows Server 2025)。
//! - 子の枠の点も手続きに尋ねる (guest/formstay.golden の point.panel.edge)。
//! - 題名の欄の内側 (左右と上から縁の幅より内) では手続きに尋ねずにそのウィンドウ。上の縁の残りは、アイコンとボタンと題名の
//!   並びで変わる ([`asks`]、guest/formmove.golden。題名の欄がある大きさを変えられないウィンドウ)。
//! - 縁の幅と題名の欄までの高さは実行ファイルの求める Windows の版で変わる (版 6.0 からは 8 と 31、前は 3 と 26。guest/formedge.golden・
//!   formedge400.golden)。境の決まりは同じ。
//! - 画面の外の点は NULL、画面の上でウィンドウの無い点はデスクトップ。最後のエラーは変えない。


use sake_user32_core::template::Styles;
use sake_user32_core::childframe::captioned_insets;
use sake_user32_core::mapping::extent;
use crate::api::procedure_args;
use core::fmt::Debug;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::Api;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_geom::Size;
use sake_save::Save;
use sake_user32_core::frompoint::{HitTest, View, WindowFromPoint};
use sake_user32_core::hit::{Bar, child_hit, Bounds, Frame, frame_hit, measured_frame};

use crate::frame::{FrameEra, Insets};
use crate::input::point_lparam;
use crate::retrieve::WM_NCHITTEST;
use crate::{Family, Point, User, Window, desktop};

/// 点のウィンドウの関数。
pub static APIS: [Api; 1] = [
    row!(User32, "WindowFromPoint", narrow step(view) WindowFromPoint, crate::frame::FirstUse::UNMEASURED),
];

/// 枠の太さの決まり方 `era` での、種類 `kind` の測った枠 (題名の欄までで、メニューの行は含まない)。
///
/// # 契約
/// - 後: 縁は `Fixed` なら [`FrameEra::captioned`]、`Sizing` なら [`FrameEra::sizing`]。上はそれに題名の欄の高さを足したもの @test(sake::guests formedge400::the_default_host_matches_windows) @test(sake::guests formstay400::the_default_host_matches_windows)
const fn insets(kind: Frame, era: FrameEra) -> Insets {
    captioned_insets(match kind {
        Frame::Fixed => era.captioned(),
        Frame::Sizing => FrameEra::sizing(),
    })
}

/// `frame` の左右と下の縁と、上の縁。
///
/// # 契約
/// - 後: `frame` の border と top @test(sake::guests formedge::the_default_host_matches_windows)
const fn bounds(frame: Insets) -> Bounds {
    Bounds { border: frame.border, top: frame.top }
}

/// ウィンドウの左上から見た点と、ウィンドウの大きさ。
///
/// # 契約
/// - 後: 左上からの x・y と、幅・高さ (回る) @test(sake::guests formmove::the_default_host_matches_windows)
const fn inside(window: &Window, pt: Point) -> (Size<i32>, Point) {
    let rect = window.window;
    (extent(rect), rect.to_client(pt))
}

/// 枠 (クライアントの外) の点 `pt` の WM_NCHITTEST の既定の答え。
///
/// # 契約
/// - 拒む: [`measured_frame`] の `Fixed` でないかメニューの行のあるウィンドウ、[`frame_hit`] の拒む点なら `None`
/// - 後: [`frame_hit`]、題名の欄と大きさの枠のある子は [`child_hit`] @test(sake::guests childcaption::the_default_host_matches_windows) @test(sake::guests formmove::the_default_host_matches_windows)
pub(super) fn default_hit(window: &Window, menu: bool, era: FrameEra, pt: Point) -> Option<u32> {
    if matches!(window.family, Family::Child { .. }) && crate::child::nonclient::captioned_child(Styles { style: window.style, ex_style: window.ex_style }) {
        let (size, at) = inside(window, pt);
        let bar = if window.style & crate::frame::WS_VSCROLL != 0 { Bar::Vertical } else { Bar::None };
        return child_hit(bar, size, at);
    }
    if menu || !matches!(measured_frame(window.style), Some(Frame::Fixed)) {
        return None;
    }
    let (size, at) = inside(window, pt);
    frame_hit(bounds(insets(Frame::Fixed, era)), size, at)
}

/// WindowFromPoint の借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let thread = ctx.thread();
    let fixed = FrameEra::of(ctx.core().subsystem_version).map(|era| captioned_insets(era.captioned()));
    let user = ctx.dll();
    View {
        screen: desktop::desktop_rect(user.desktop.screen()),
        stack: user.desktop.stack.front_first().to_vec(),
        windows: &user.windows,
        thread,
        fixed,
        sizing: captioned_insets(FrameEra::sizing()),
    }
}

impl Carry<User> for HitTest {
    fn carry<N: Save + Clone + Debug + 'static>(self, _: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let pt = Point { x: self.x, y: self.y };
        let args = procedure_args(self.hwnd, WM_NCHITTEST, Arg::Value(0), Arg::Value(point_lparam(pt)));
        Ok(Carried::Later(Reply::Call(Callback { target: self.target, args, then: keep.then() })))
    }

    fn received(arrived: Arrived<'_>) -> Result<u32, End> {
        arrived.result()
    }
}
