//! カーソルの中身 (GetIconInfo)。
//!
//! 実機 (guest/d3d8cursor.golden): 白黒のカーソルのマスクは、AND の面の下に XOR の面を続けた倍の高さの絵で、色の絵は無い。アルファを持つ色の
//! カーソルのマスクは AND の面で、色の絵は画素のまま。呼ぶたびに新しいビットマップを作る。

use super::User;
use super::cursor::{Cursor, Hcursor, Xor};
use super::needs::{mono_bitmap, packed_bitmap};
use crate::end::End;
use crate::guest::{Va, host_len, le_bytes};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::packed::Pixels;
use crate::win::gdi32::surface::Rgb;

/// カーソルの中身の関数。
pub static APIS: [Api; 1] = [api!(User32, "GetIconInfo", get_icon_info)];

/// 白黒の面の、幅 `width` の行のバイト数。
///
/// # 契約
/// - 後: 画素の入る一番小さい、2 バイトの倍数 (幅 0 なら 1) @kani(user_icon_rows)
///
/// 篩型で絞らない: 幅はどの値でも
#[flux_rs::spec(fn(u32) -> usize)]
pub(super) fn plane_row(width: u32) -> usize {
    host_len(width).div_ceil(16).saturating_mul(2).max(1)
}

/// 白黒の面 `plane` (行は 2 バイトの境へ揃える) の、幅 `width` の画素。
///
/// # 契約
/// - 後: 上の行から、1 のビットが白、0 のビットが黒 @test(sake::guests d3d8cursor::the_default_host_matches_windows)
///
/// 篩型で絞らない: 面と幅はどの値でも (在る行だけを並べる)
#[flux_rs::spec(fn(&[u8], u32) -> Vec<Rgb>)]
fn shades(plane: &[u8], width: u32) -> Vec<Rgb> {
    let mut colors = Vec::new();
    for line in plane.chunks_exact(plane_row(width)) {
        for x in 0..width {
            let is_white = line.get(host_len(x / 8)).is_some_and(|byte| byte << (x % 8) & 0x80 != 0);
            let level = if is_white { u8::MAX } else { 0 };
            colors.push(Rgb { red: level, green: level, blue: level });
        }
    }
    colors
}

/// 画素 `texels` (0xAARRGGBB) の、色と上の 8 ビット。
///
/// # 契約
/// - 後: 画素の順の色とアルファ @test(sake::guests d3d8cursor::the_default_host_matches_windows)
///
/// 篩型で絞らない: 画素はどの値でも
#[flux_rs::spec(fn(&[u32]) -> Pixels)]
fn tinted(texels: &[u32]) -> Pixels {
    let (mut colors, mut spare) = (Vec::with_capacity(texels.len()), Vec::with_capacity(texels.len()));
    for texel in texels {
        let [blue, green, red, alpha] = texel.to_le_bytes();
        colors.push(Rgb { red, green, blue });
        spare.push(alpha);
    }
    Pixels { colors, spare: Some(spare) }
}

/// GetIconInfo。
///
/// # 契約
/// - 拒む: 系のカーソル、資源の色のカーソルとアイコン (Windows で測っていない)、書けない構造体なら `End`
/// - 後: 無いカーソルか NULL は、何も書かずに ERROR_INVALID_CURSOR_HANDLE で FALSE。作ったカーソルは (0、指す所、マスクと色のビットマップ) を書いて TRUE @test(sake::guests d3d8cursor::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ビットマップを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_icon_info(ctx: &mut Ctx<'_, '_, User>, (icon, info): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetIconInfo";
    let unmeasured = || unsupported(API, User32Case::UnmeasuredIconParts);
    let handle = Hcursor(icon);
    if ctx.dll().cursors.is_foreign(handle) || super::icons::is_shared_cursor(handle) {
        return Err(unmeasured());
    }
    let Some(Cursor { hot: (x, y), size: (width, height), and, xor }) = ctx.dll().cursors.cursor(handle).cloned() else {
        return ctx.fail(WinError::INVALID_CURSOR_HANDLE, FALSE);
    };
    let (mask, color) = match xor {
        Xor::Mono(xor) => {
            let mut shades_of = shades(&and, width);
            shades_of.extend(shades(&xor, width));
            (mono_bitmap(ctx, width, height.saturating_mul(2), shades_of)?, 0)
        }
        Xor::Solid(texels) => (mono_bitmap(ctx, width, height, shades(&and, width))?, packed_bitmap(ctx, width, height, tinted(&texels))?),
        Xor::Color(_) => return Err(unmeasured()),
    };
    let words = [0, x.cast_unsigned(), y.cast_unsigned(), mask, color];
    let process = ctx.core().process;
    abi::write_bytes(process, ctx.env(), Va::new(info), &le_bytes(&words)).or_unsupported(API, User32Case::UnwritableOut)?;
    Ok(Reply::Return(TRUE))
}
