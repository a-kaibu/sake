//! 選択の間の描く仕事: 面には書かず、当たりとラスタの位置だけを進める (guest/glselect.golden の pixels.*)。

use super::job::Job;
use crate::context::Context;
use crate::shared::Shared;

/// 選択の間の仕事 `job` を行う。選択の間でないか、画素を読む仕事なら偽で、何もしない。高さ `height` は描く先の面のもの。
///
/// # 契約
/// - 後: 形は当たりに、ラスタの位置は動いて使えれば当たりになる。glBitmap は位置だけを進める @test(picked_jobs_leave_the_surface)
pub(super) fn picked(context: &mut Context, shared: &mut Shared, job: &Job, height: u32) -> bool {
    if !context.selection.is_selecting() {
        return false;
    }
    match job {
        Job::Read(_) | Job::Whole(..) | Job::Part(..) => return false,
        Job::Raster(place) => context.pick_raster(*place, height),
        Job::Rectangle([from, to]) => context.pick_rectangle(shared, *from, *to),
        Job::Shape(primitive, vertices) => context.pick_shape(*primitive, vertices),
        Job::Bits(bitmap, _) => {
            if context.groups.current.raster.valid {
                context.groups.current.raster.advance(bitmap.step);
            }
        }
        Job::Clear(_) | Job::Accum(..) | Job::Copy { .. } | Job::Blit(_) | Job::Pixels(..) => {}
    }
    true
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_geom::Size;

    use super::picked;
    use crate::context::Context;
    use crate::format::Number;
    use crate::render::job::Job;
    use crate::shared::Shared;

    proptest! {
        /// 選択の間だけ、ラスタの位置が当たりになる。
        #[test]
        fn picked_jobs_leave_the_surface(x in -0.9f32..0.9, y in -0.9f32..0.9) {
            let mut context = Context::new(Number::new(1).unwrap().format(), Size { width: 8, height: 8 });
            let job = Job::Raster([x, y, 0.0, 1.0]);
            prop_assert!(!picked(&mut context, &mut Shared::default(), &job, 8));
            context.selection.give(8, 0).unwrap();
            context.selection.switch(0x1c02).unwrap();
            prop_assert!(picked(&mut context, &mut Shared::default(), &job, 8));
            prop_assert_eq!(context.selection.switch(0x1c00).map(|left| left.answer()), Ok(1));
        }
    }
}
