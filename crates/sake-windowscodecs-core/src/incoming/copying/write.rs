//! 絵の行を、ゲームの置き場へ書く。

use sake_image::{Format, Picture, Rect};
use sake_winapi::step::Halt;

use super::{Copying, State, broken};
use crate::answering::Stop;
use crate::frame::{self, Stopped};
use crate::grid::{Grid, lines};
use crate::source::pixels::laid;

/// 絵 `picture` の矩形 `rect` の行を置き場へ書く。
pub(super) fn placed(state: &mut State<'_>, copying: &Copying, picture: &Picture, rect: Rect) -> Result<(), Stop> {
    let seen: Vec<u32> = lines(rect).collect();
    let rows = drawn(picture, rect, &seen)?;
    Ok(laid(&mut state.guest, &rows, (picture.format, rect.size.width), Grid { at: copying.out.get(), stride: copying.stride })?)
}

/// 矩形 `rect` の行を 0 の画素にする。
pub(super) fn blank(state: &mut State<'_>, copying: &Copying, format: Format, rect: Rect) -> Result<(), Stop> {
    let row = usize::try_from(format.row_bytes(rect.size.width)).map_err(|_| broken("行の長さ"))?;
    let count = lines(rect).count();
    let rows = crate::source::rows::Rows { bytes: vec![0; row.saturating_mul(count)], whole: true };
    Ok(laid(&mut state.guest, &rows, (format, rect.size.width), Grid { at: copying.out.get(), stride: copying.stride })?)
}

/// 絵の矩形の行 `seen` の詰めた画素。
pub(super) fn drawn(picture: &Picture, rect: Rect, seen: &[u32]) -> Result<crate::source::rows::Rows, Stop> {
    frame::drawn::<Halt>(picture, rect, seen).map_err(|stopped| match stopped {
        Stopped::Case(case) => Stop::Halted(Halt::Refused(case.into())),
        Stopped::Refused(refusal) => Stop::Refused(refusal),
        Stopped::Broken(what) => Stop::Halted(Halt::Broken(sake_core::end::Broken::State(what))),
        Stopped::Host(halt) => Stop::Halted(halt),
    })
}
