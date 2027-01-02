//! 描く先を作る関数の他の 33 個の関数。設定を読む (`get`)・替える (`set`)、保存と入れ物 (`states`)、ワールド変換 (`world`) に分ける。

use sake_gdiplus_rules::arithmetic::Arithmetic;
use sake_gdiplus_rules::graphics::Graphics;
use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::status::Status;
use sake_ordered::BTreeMap;
use sake_winapi::args::{EnumNumber, GpGraphics};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::objects::{answer, held, held_mut};

mod get;
mod points;
mod set;
mod states;
#[cfg(test)]
mod tests;
mod world;

pub use get::{
    get_compositing_mode, get_compositing_quality, get_dpi_x, get_dpi_y, get_interpolation_mode, get_page_scale, get_page_unit, get_rendering_origin,
    get_pixel_offset_mode, get_smoothing_mode, get_text_contrast, get_text_rendering_hint,
};
pub use points::{transform_points, transform_points_i};
pub use set::{reset_page_transform, 
    set_compositing_mode, set_compositing_quality, set_interpolation_mode, set_page_scale, set_page_unit, set_rendering_origin,
    set_pixel_offset_mode, set_smoothing_mode, set_text_contrast, set_text_rendering_hint,
};
pub use states::{begin_container, begin_rect_container, begin_rect_container_i, end_container, restore_graphics, save_graphics};
pub use world::{
    get_world_transform, multiply_world_transform, reset_world_transform, rotate_world_transform, scale_world_transform, set_world_transform,
    translate_world_transform,
};

/// 描く先の関数の借りる状態。
pub struct State<'a> {
    /// GDI+ が起きているか。
    pub running: bool,
    /// 描く先の表。
    pub graphics: &'a mut BTreeMap<u32, Graphics>,
    /// 行列の表。
    pub matrices: &'a mut BTreeMap<u32, Matrix>,
    /// これまでに配った、保存と入れ物の番号の数。
    pub states: &'a mut u32,
    /// 単精度の計算の丸めの向き。
    pub arithmetic: Arithmetic,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl State<'_> {
    /// 描く先 `graphics` を `change` で替える。`change` は、拒むときは何も変えない。
    fn adjust(&mut self, graphics: GpGraphics, change: impl FnOnce(&mut Graphics) -> Result<(), Status>) -> Result<Answer, Halt> {
        Ok(answer(match held_mut(self.graphics, graphics.0)? {
            Ok(held) => match change(held) {
                Ok(()) => Status::Ok,
                Err(status) => status,
            },
            Err(status) => status,
        }))
    }

    /// 描く先についての 32 ビットの答え `ask` を `out` へ書く。
    fn tell(&mut self, graphics: GpGraphics, out: Va, ask: impl FnOnce(&Graphics) -> u32) -> Result<Answer, Halt> {
        if graphics.0 == 0 || out.get() == 0 {
            return Ok(answer(Status::InvalidParameter));
        }
        let word = match held(self.graphics, graphics.0)? {
            Ok(held) => ask(held),
            Err(status) => return Ok(answer(status)),
        };
        self.guest.write(out, &word.to_le_bytes())?;
        Ok(answer(Status::Ok))
    }
}

/// `GdipDeleteGraphics(描く先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 描く先が NULL なら InvalidParameter、他は消して Ok。元の絵や DC は残る @test(sake_gdiplus_core::graphics::calls::tests::flush_and_delete_answer_for_their_target)
pub fn delete_graphics(state: State<'_>, (graphics,): (GpGraphics,)) -> Result<Answer, Halt> {
    if let Err(status) = held(state.graphics, graphics.0)? {
        return Ok(answer(status));
    }
    state.graphics.remove(&graphics.0);
    Ok(answer(Status::Ok))
}

/// `GdipFlush(描く先, 待ち方)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 描く先が NULL なら InvalidParameter、他は待ち方の番号によらず Ok。描いたものは呼ぶ前から絵にある @test(sake_gdiplus_core::graphics::calls::tests::flush_and_delete_answer_for_their_target)
pub fn flush(state: State<'_>, (graphics, _intention): (GpGraphics, EnumNumber)) -> Result<Answer, Halt> {
    Ok(answer(match held(state.graphics, graphics.0)? {
        Ok(_) => Status::Ok,
        Err(status) => status,
    }))
}
