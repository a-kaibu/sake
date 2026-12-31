//! 絵の行を、ゲームの置き場へ書く。

use sake_image::{Picture, Rect};
use sake_winapi::step::Halt;

use super::{Copying, State};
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

/// 絵の矩形の行 `seen` の詰めた画素。
pub(super) fn drawn(picture: &Picture, rect: Rect, seen: &[u32]) -> Result<crate::source::rows::Rows, Stop> {
    frame::drawn::<Halt>(picture, rect, seen).map_err(|stopped| match stopped {
        Stopped::Case(case) => Stop::Halted(Halt::Refused(case.into())),
        Stopped::Refused(refusal) => Stop::Refused(refusal),
        Stopped::Broken(what) => Stop::Halted(Halt::Broken(sake_core::end::Broken::State(what))),
        Stopped::Host(halt) => Stop::Halted(halt),
    })
}
