//! フィードバックの間の描く仕事: 面には書かず、形と画素の呼び出しの記録を足す (guest/glfeedback.golden、Windows 実機)。

use super::job::Job;
use crate::cases::GlCase;
use crate::context::Context;
use crate::feedback::shapes::{Target, UnsetCoords, feed};
use crate::feedback::{Record, Token};
use crate::names::Primitive;
use crate::shape::camera::Vertex;
use crate::shape::two_side::Setting;
use crate::shared::Shared;
use crate::state::unit_coords;

/// フィードバックの間の仕事 `job` を行う。画素を読む仕事なら偽で、何もしない。高さ `height` は描く先の面のもの。
///
/// # Errors
///
/// 値を入れていないテクスチャの座標を書く形。
///
/// # 契約
/// - 後: 形と画素の呼び出しは記録になり、ラスタの位置は動く。消す呼び出しは何も書かない @test(fed_jobs_leave_the_surface)
pub(super) fn fed(context: &mut Context, shared: &mut Shared, job: &Job, height: u32) -> Result<bool, GlCase> {
    match job {
        Job::Read(_) | Job::Whole(..) | Job::Part(..) => return Ok(false),
        Job::Raster(place) => context.move_raster(*place, height),
        Job::Rectangle([from, to]) => {
            let corners = context.rectangle_corners(shared, *from, *to);
            context.feed_shape(Primitive::Quads, &corners, height)?;
        }
        Job::Shape(primitive, vertices) => context.feed_shape(*primitive, vertices, height)?,
        Job::Bits(bitmap, _) => {
            if context.groups.current.raster.valid {
                context.feed_raster(Token::Bitmap, height);
                context.groups.current.raster.advance(bitmap.step);
            }
        }
        Job::Pixels(..) => context.feed_raster(Token::DrawPixel, height),
        Job::Copy { .. } => context.feed_raster(Token::CopyPixel, height),
        Job::Clear(_) | Job::Accum(..) | Job::Blit(_) => {}
    }
    Ok(true)
}

impl Context {
    /// 形を記録し、描いたときと同じに今の色を描いたものにする。
    fn feed_shape(&mut self, primitive: Primitive, vertices: &[Vertex], height: u32) -> Result<(), GlCase> {
        let target = Target { format: self.format, height };
        if let Some(feeding) = self.selection.feeding() {
            feed(&self.groups, target, primitive, vertices, feeding).map_err(|UnsetCoords| GlCase::UnsetFeedbackCoords)?;
        }
        self.latch.drawn(Setting::of(&self.groups));
        self.mark_drawn();
        Ok(())
    }

    /// ラスタの位置が使えるなら、画素の呼び出し `token` とその位置を記録する。
    fn feed_raster(&mut self, token: Token, height: u32) {
        let raster = self.groups.current.raster;
        if let Some(feeding) = self.selection.feeding().filter(|_| raster.valid) {
            feeding.token(token);
            feeding.vertex(&Record { place: raster.fed(height), color: raster.color, coords: unit_coords(&raster.coords, 0) });
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_geom::Size;

    use super::fed;
    use crate::context::Context;
    use crate::format::Number;
    use crate::render::job::Job;
    use crate::shared::Shared;

    proptest! {
        /// 使える位置の画素の呼び出しは、記録の値の数になる。
        #[test]
        fn fed_jobs_leave_the_surface(x in -0.9f32..0.9, y in -0.9f32..0.9) {
            let mut context = Context::new(Number::new(1).unwrap().format(), Size { width: 8, height: 8 });
            context.selection.take_back(crate::select::Offered { size: 32, kind: 0x600, at: 0 }).unwrap();
            context.selection.switch(0x1c01).unwrap();
            let mut shared = Shared::default();
            prop_assert_eq!(fed(&mut context, &mut shared, &Job::Raster([x, y, 0.0, 1.0]), 8), Ok(true));
            prop_assert_eq!(fed(&mut context, &mut shared, &Job::Copy { area: [0; 4], source: 0x1800, apart: false }, 8), Ok(true));
            prop_assert_eq!(context.selection.switch(0x1c00).map(|left| left.answer()), Ok(3));
        }
    }
}
