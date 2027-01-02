//! Common-Controls 6 の押しボタンの面の絵 (日本語版 Windows 808 の guest/wizpaint.ja-golden の画素)。
//!
//! 外側の 1 画素は親の背景のまま、その中に、四隅 4 × 4 の決まった画素と、その間の幅 1 の辺と、中の一色を置く。四隅の画素は親の背景
//! COLOR_3DFACE (0xF0F0F0) と混ざった色。既定の押しボタンはフォーカスが無くても青い枠のまま。

use sake_geom::{Point, Size};
use sake_gdi32::look::Op;
use sake_gdi32::surface::{Area, Rgb};
use sake::end::End;
use sake::text::Wide;
use sake::win::api::unsupported;
use sake::win::state;
use super::super::{Family, Hwnd};
use crate::User;
use crate::cases::User32Case;

/// 測ったボタンの幅 (guest/wizpaint と、guest/wizlong の「参照」のボタン)。
const WIDTHS: [u32; 2] = [97, 88];
/// 測ったボタンの高さ。
const HEIGHT: u32 = 21;
/// 隅の一辺。
const CORNER: i64 = 4;
/// 中の色。
const INSIDE: u32 = 0xFD_FDFD;

/// 枠の色 (0xRRGGBB)。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Face {
    /// 上と左と右の辺。
    edge: u32,
    /// 下の辺。
    under: u32,
    /// 左上・右上・左下・右下の隅の画素 (上の行から)。
    corners: [[[u32; 4]; 4]; 4],
}

/// 既定の押しボタン。
const DEFAULT: Face = Face {
    edge: 0x00_78D4,
    under: 0x00_6BBE,
    corners: [
        [[0xF0_F0F0, 0xD2_E1ED, 0x3C_96DB, 0x0F_80D6], [0xD2_E1ED, 0x0F_80D6, 0x7F_BBE9, 0xED_F5FB], [0x4B_9EDD, 0x8F_C3EC, 0xFD_FDFD, 0xFD_FDFD], [0x00_78D4, 0xED_F5FB, 0xFD_FDFD, 0xFD_FDFD]],
        [[0x00_78D4, 0x4B_9DDD, 0xD2_E1ED, 0xF0_F0F0], [0xED_F5FB, 0x8E_C3EB, 0x0F_7FD6, 0xD2_E1ED], [0xFD_FDFD, 0xFD_FDFD, 0x7E_BAE8, 0x3C_96DB], [0xFD_FDFD, 0xFD_FDFD, 0xED_F5FA, 0x0F_7FD6]],
        [[0x0F_80D6, 0xED_F5FB, 0xFD_FDFD, 0xFD_FDFD], [0x3C_96DB, 0x7E_BAE9, 0xFD_FDFD, 0xFD_FDFD], [0xD2_E1EC, 0x0F_80D6, 0x8E_C3EB, 0xED_F5FB], [0xF0_F0F0, 0xD2_E1EC, 0x4B_96D0, 0x00_6CBF]],
        [[0xFD_FDFD, 0xFD_FDFD, 0xED_F5FA, 0x00_78D4], [0xFD_FDFD, 0xFD_FDFD, 0x8E_C2EB, 0x4B_9DDD], [0xED_F5FB, 0x7E_BAE8, 0x0F_80D6, 0xD2_E1EC], [0x0F_73C1, 0x3C_8FCF, 0xD2_E1EC, 0xF0_F0F0]],
    ],
};

/// 他の押しボタン。
const NORMAL: Face = Face {
    edge: 0xD0_D0D0,
    under: 0xBA_BABA,
    corners: [
        [[0xF0_F0F0, 0xEC_ECEC, 0xD8_D8D8, 0xD2_D2D2], [0xEC_ECEC, 0xD2_D2D2, 0xE7_E7E7, 0xFB_FBFB], [0xDA_DADA, 0xEA_EAEA, 0xFD_FDFD, 0xFD_FDFD], [0xD0_D0D0, 0xFA_FAFA, 0xFD_FDFD, 0xFD_FDFD]],
        [[0xD0_D0D0, 0xDA_DADA, 0xEC_ECEC, 0xF0_F0F0], [0xFB_FBFB, 0xE9_E9E9, 0xD2_D2D2, 0xEC_ECEC], [0xFD_FDFD, 0xFD_FDFD, 0xE6_E6E6, 0xD8_D8D8], [0xFD_FDFD, 0xFD_FDFD, 0xFA_FAFA, 0xD2_D2D2]],
        [[0xD2_D2D2, 0xFA_FAFA, 0xFD_FDFD, 0xFD_FDFD], [0xD8_D8D8, 0xE6_E6E6, 0xFD_FDFD, 0xFD_FDFD], [0xEC_ECEC, 0xD2_D2D2, 0xE9_E9E9, 0xFA_FAFA], [0xF0_F0F0, 0xEC_ECEC, 0xCD_CDCD, 0xBB_BBBB]],
        [[0xFD_FDFD, 0xFD_FDFD, 0xFA_FAFA, 0xD0_D0D0], [0xFD_FDFD, 0xFD_FDFD, 0xE9_E9E9, 0xDA_DADA], [0xFA_FAFA, 0xE6_E6E6, 0xD2_D2D2, 0xEC_ECEC], [0xBD_BDBD, 0xCC_CCCC, 0xEC_ECEC, 0xF0_F0F0]],
    ],
};

/// 0xRRGGBB の色。
///
/// # 契約
/// - 後: 上から赤・緑・青の 8 ビットずつ @kani(user_themed_button_face)
#[must_use]
#[flux_rs::spec(fn(u32) -> Rgb)]
pub(super) const fn color(value: u32) -> Rgb {
    let [blue, green, red, _] = value.to_le_bytes();
    Rgb { red, green, blue }
}

/// 大きさ `size` のボタンの面の絵を測ったか。
///
/// # 契約
/// - 後: 測った大きさなら真 @kani(user_themed_button_face)
#[must_use]
#[flux_rs::spec(fn(Size<u32>) -> bool)]
pub(super) const fn measured(Size { width, height }: Size<u32>) -> bool {
    (width == WIDTHS[0] || width == WIDTHS[1]) && height == HEIGHT
}

/// 幅 `width`・高さ `height` のボタンの面の、中の一色と四つの辺の矩形。
///
/// # 契約
/// - 後: 中・上・下・左・右の順の矩形。隅の他の、外側の 1 画素の内側を重ならずに覆う @kani(user_themed_button_face)
#[must_use]
#[flux_rs::spec(fn((i64, i64)) -> [Area; 5])]
pub(super) const fn sides((width, height): (i64, i64)) -> [Area; 5] {
    let (right, bottom) = (width.saturating_sub(1), height.saturating_sub(1));
    let inner = CORNER.saturating_add(1);
    let (near_right, near_bottom) = (right.saturating_sub(CORNER), bottom.saturating_sub(CORNER));
    [
        Area { left: 2, top: 2, right: right.saturating_sub(1), bottom: bottom.saturating_sub(1) },
        Area { left: inner, top: 1, right: near_right, bottom: 2 },
        Area { left: inner, top: bottom.saturating_sub(1), right: near_right, bottom },
        Area { left: 1, top: inner, right: 2, bottom: near_bottom },
        Area { left: right.saturating_sub(1), top: inner, right, bottom: near_bottom },
    ]
}

/// 大きさ `(width, height)` の押しボタン (`default` なら既定の) の面を描く並び。
///
/// # 契約
/// - 後: 中・辺・四隅の画素の順の並び @test(sake::guests japan::wizpaint::the_japanese_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(bool, Size<u32>) -> Vec<Op>)]
pub(super) fn ops(default: bool, Size { width, height }: Size<u32>) -> Vec<Op> {
    let face = if default { &DEFAULT } else { &NORMAL };
    let (width, height) = (i64::from(width), i64::from(height));
    let [inside, top, bottom, left, right] = sides((width, height));
    let mut ops = vec![
        Op::Fill(inside, color(INSIDE)),
        Op::Fill(top, color(face.edge)),
        Op::Fill(bottom, color(face.under)),
        Op::Fill(left, color(face.edge)),
        Op::Fill(right, color(face.edge)),
    ];
    let (far_x, far_y) = (width.saturating_sub(CORNER).saturating_sub(1), height.saturating_sub(CORNER).saturating_sub(1));
    for (corner, (x, y)) in face.corners.iter().zip([(1, 1), (far_x, 1), (1, far_y), (far_x, far_y)]) {
        for (row, y) in corner.iter().zip(y..) {
            for (pixel, x) in row.iter().zip(x..) {
                ops.push(Op::Fill(Area::at(Point { x, y }, Size { width: 1, height: 1 }), color(*pixel)));
            }
        }
    }
    ops
}

#[cfg(kani)]
mod proofs;

/// 描くボタンの、親と番号、クライアントの大きさ、題名。
pub(super) struct Button {
    pub parent: Hwnd,
    pub id: u32,
    pub size: Size<u32>,
    pub text: Wide,
}

/// 子のボタン `hwnd` の描くための値。
///
/// # 契約
/// - 拒む: 測っていない大きさは `End`、無いウィンドウと子でないウィンドウは内部の不変条件の違反
/// - 後: 今の値 @test(sake::guests japan::wizpaint::the_japanese_host_matches_windows)
pub(super) fn measured_button(user: &User, api: &'static str, hwnd: Hwnd) -> Result<Button, End> {
    let window = user.window(hwnd.0).ok_or(state("描くボタンが無い"))?;
    let Family::Child { parent, id } = window.family else { return Err(state("子でないボタン")) };
    let size = window.client().size();
    if !measured(size) {
        return Err(unsupported(api, User32Case::UnmeasuredControlFace));
    }
    Ok(Button { parent, id, size, text: window.text.clone() })
}
