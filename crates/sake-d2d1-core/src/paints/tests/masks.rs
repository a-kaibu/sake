//! FillOpacityMask の性質。

use super::*;

proptest! {
    /// 縁を滑らかにするか、知らない内容の種類なら誤りを覚えて何も積まない。他は一つの塗りを積む。
    #[test]
    fn a_mask_fills_only_when_aliased_and_the_content_is_known(aliased in any::<bool>(), content in 0_u32..5) {
        let (mut world, mut memory) = world(true);
        world.target.state.smoothing = u32::from(aliased);
        let answer = fill_opacity_mask(painter(&mut world, &mut memory), (TARGET, BRUSH, BRUSH, EnumNumber(content), NONE, NONE));
        prop_assert_eq!(answer, ANSWER);
        let expected = match (aliased, content > 2) {
            (false, _) => Some(WRONG_STATE),
            (true, true) => Some(0x8007_0057),
            (true, false) => None,
        };
        prop_assert_eq!(fault(&world), expected);
        prop_assert_eq!(world.target.queue.pending(), expected.is_none());
    }
}
