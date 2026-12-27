use proptest::prelude::*;
use sake_geom::Point;

use super::{Blit, Composite};
use crate::form::{BGRA, Format, PREMULTIPLIED};
use crate::image::{Area, Image};

fn composite() -> impl Strategy<Value = Composite> {
    prop::sample::select(Composite::ALL.to_vec())
}

proptest! {
    #[test]
    fn a_transparent_source_keeps_or_clears(how in composite(), under in any::<[u8; 4]>()) {
        let mixed = how.mix([0; 4], under);
        if how.bounded() {
            prop_assert_eq!(mixed, under);
        } else {
            prop_assert_eq!(mixed, [0; 4]);
        }
    }

    #[test]
    fn copies_and_overs_are_exact(source in any::<u8>(), under in any::<[u8; 4]>()) {
        let source = [source, source, source, 255];
        prop_assert_eq!(Composite::SourceCopy.mix(source, under), source);
        prop_assert_eq!(Composite::Over.mix(source, under), source);
    }

    #[test]
    fn outside_the_part_is_transparent(x in 0u32..8, y in 0u32..8, origin in -3i32..4) {
        let Some(mut image) = Image::new([2, 2], Format { code: BGRA, alpha: PREMULTIPLIED }) else { return Ok(()) };
        image.paint(Point { x: 1, y: 1 }, [9; 4]);
        let blit = Blit { image, origin: [origin, origin], part: [0, 0, 2, 2], composite: Composite::Over, area: Area::whole([8, 8].into()) };
        let inside = |at: u32| i32::try_from(at).is_ok_and(|at| at.saturating_sub(origin) == 1);
        prop_assert_eq!(blit.source(Point { x, y }) == [9; 4], inside(x) && inside(y));
    }
}
