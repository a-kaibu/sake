//! opengl32 が他の DLL とプロセス全体に頼むこと。opengl32 の処理の関数が自分の状態 ([`super::Opengl32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::win::Windows;
use crate::win::ctx::Ctx;
use crate::win::gdi32::{Hgdi, Surface};

use super::Opengl32;
use super::formats::{Aim, Target};

/// ハンドル `dc` が何か。
///
/// # 契約
/// - 後: gdi32 の DC の表と user32 のウィンドウの表から、使える DC か、消した DC か、DC でないか @test(sake::guests wglctx::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (探すだけ)
#[flux_rs::spec(fn(&Ctx<Opengl32>, u32) -> Aim)]
pub(super) fn aim(ctx: &Ctx<'_, '_, Opengl32>, dc: u32) -> Aim {
    aim_of(ctx.view(), Hgdi(dc))
}

/// [`aim`] の中身。gdi32 の画素の形式の関数も使う。
///
/// # 契約
/// - 後: gdi32 の DC の表と user32 のウィンドウの表から、使える DC か、消した DC か、DC でないか @test(sake::guests pixopen::the_default_host_matches_windows)
pub(in crate::win) fn aim_of(win: &Windows, dc: Hgdi) -> Aim {
    let Some(state) = win.gdi32.dc_ref(dc) else {
        return if win.gdi32.is_dead_dc(dc) { Aim::Ended } else { Aim::NotDc };
    };
    match state.surface() {
        Surface::Window(hwnd) => match win.user32.window(hwnd.0) {
            Some(window) => Aim::Live { target: Target::Window(hwnd), depth: 32, size: window.client.size() },
            None => Aim::Ended,
        },
        Surface::Screen => Aim::Live { target: Target::Screen, depth: 32, size: screen_size(win) },
        Surface::Bitmap(bitmap) => {
            let depth = win.gdi32.dib_of(state).map_or(1, |dib| u32::from(dib.layout.depth().bits()));
            Aim::Live { target: Target::Memory(dc), depth, size: win.gdi32.bitmap(bitmap).map_or((1, 1), crate::win::gdi32::Bitmap::size) }
        }
    }
}

/// 画面の幅と高さ。
///
/// # 契約
/// - 後: ゲストから見える画面の大きさ @test(sake::guests pixopen::the_default_host_matches_windows)
fn screen_size(win: &Windows) -> (u32, u32) {
    let (width, height) = win.user32.desktop.screen.size();
    (width.unsigned_abs(), height.unsigned_abs())
}
