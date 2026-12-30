//! 線の端の 23 個の関数。

use sake_gdiplus_rules::cap::{Arrow, Cap, LineCap, Part, fits};
use sake_gdiplus_rules::path::Path;
use sake_gdiplus_rules::status::Status;
use sake_ordered::BTreeMap;
use sake_vector::real::Real;
use sake_winapi::args::{Bool32, EnumNumber, GpCap, GpPath};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::GdiplusCase;
use crate::objects::{Shelf, answer, give, held, held_mut, refused};

mod arrow;
mod custom;
#[cfg(test)]
mod tests;

pub use arrow::{
    get_adjustable_arrow_cap_fill_state, get_adjustable_arrow_cap_height, get_adjustable_arrow_cap_middle_inset,
    get_adjustable_arrow_cap_width, set_adjustable_arrow_cap_fill_state, set_adjustable_arrow_cap_height,
    set_adjustable_arrow_cap_middle_inset, set_adjustable_arrow_cap_width,
};
pub use custom::{
    clone_custom_line_cap, create_adjustable_arrow_cap, create_custom_line_cap, delete_custom_line_cap,
    get_custom_line_cap_base_cap, get_custom_line_cap_base_inset, get_custom_line_cap_stroke_caps,
    get_custom_line_cap_stroke_join, get_custom_line_cap_type, get_custom_line_cap_width_scale,
    set_custom_line_cap_base_cap, set_custom_line_cap_base_inset, set_custom_line_cap_stroke_caps,
    set_custom_line_cap_stroke_join, set_custom_line_cap_width_scale,
};

/// 線の端の関数の借りる状態。
pub struct State<'a> {
    /// GDI+ が起きているか。
    pub running: bool,
    /// これまでに渡した物の数。
    pub made: &'a mut u32,
    /// 線の端の表。
    pub caps: &'a mut BTreeMap<u32, Cap>,
    /// 道の表。
    pub paths: &'a BTreeMap<u32, Path>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl State<'_> {
    /// 端を渡す。
    fn give(&mut self, cap: Cap, out: Va) -> Result<Answer, Halt> {
        give(Shelf { made: &mut *self.made, table: &mut *self.caps }, &mut self.guest, cap, out)
    }

    /// NULL を `out` へ書いて `status`。
    fn give_nothing(&mut self, status: Status, out: Va) -> Result<Answer, Halt> {
        self.guest.write(out, &[0; 4])?;
        Ok(answer(status))
    }

    /// 端についての 32 ビットの答え `ask` を `out` へ書く。
    fn tell(&mut self, cap: GpCap, out: Va, ask: impl FnOnce(&Cap) -> Result<u32, Halt>) -> Result<Answer, Halt> {
        if cap.0 == 0 || out.get() == 0 {
            return Ok(answer(Status::InvalidParameter));
        }
        let word = match held(self.caps, cap.0)? {
            Ok(cap) => ask(cap)?,
            Err(status) => return Ok(answer(status)),
        };
        self.guest.write(out, &word.to_le_bytes())?;
        Ok(answer(Status::Ok))
    }

    /// 端の値を替える。端が NULL なら InvalidParameter。
    fn change(&mut self, cap: GpCap, change: impl FnOnce(&mut Cap) -> Result<Status, Halt>) -> Result<Answer, Halt> {
        match held_mut(self.caps, cap.0)? {
            Ok(cap) => Ok(answer(change(cap)?)),
            Err(status) => Ok(answer(status)),
        }
    }

    /// ポインタ `handle` の道の写し。NULL は点の無い道とする (点の無い道を渡すのと同じ答えになる)。
    fn path_or_none(&self, handle: GpPath) -> Result<Path, Halt> {
        match held(self.paths, handle.0)? {
            Ok(path) => Ok(path.clone()),
            Err(_) => Ok(Path::default()),
        }
    }
}

fn not_an_arrow() -> Halt {
    Halt::Refused(GdiplusCase::NotAnArrow.into())
}
