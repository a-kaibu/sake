//! コマの計算の性質。

use proptest::prelude::*;

use super::*;

fn layer() -> impl Strategy<Value = Layer> {
    (0_u16..4, 0_u16..4, 0_u8..6, proptest::option::of(0_u8..2), 1_u32..4, 1_usize..4).prop_map(|(left, top, disposal, clear, width, tall)| {
        let row = (0..width).map(|x| x.to_le_bytes()[0] & 1).collect::<Vec<_>>();
        Layer { shown: Shown { left, top, delay: 0, disposal, clear }, width, rows: vec![row; tall], colors: vec![0xff00_0001, 0xff00_0002] }
    })
}

proptest! {
    #[test]
    fn composing_stays_on_the_screen(layers in proptest::collection::vec(layer(), 1..4)) {
        let fits = layers.iter().all(|layer| layer.shown.disposal <= 3 && u32::from(layer.shown.left).saturating_add(layer.width) <= 4 && usize::from(layer.shown.top).saturating_add(layer.rows.len()) <= 4);
        let frames = compose(Canvas { size: Size { width: 4, height: 4 }, ground: 7, layers: &layers });
        prop_assert_eq!(frames.is_some(), fits);
        if let Some(frames) = frames {
            prop_assert_eq!(frames.len(), layers.len());
            prop_assert!(frames.iter().all(|frame| frame.len() == 64));
        }
    }

    #[test]
    fn an_item_is_a_header_and_its_value(id in any::<u32>(), kind in any::<u16>(), at in any::<u32>(), value in proptest::collection::vec(any::<u8>(), 0..20)) {
        let item = Item { id, kind, value: value.clone() };
        let bytes = item.bytes(at).unwrap();
        prop_assert_eq!(bytes.len(), usize::try_from(item.size().unwrap()).unwrap());
        prop_assert_eq!(bytes.get(16..), Some(value.as_slice()));
        let head = id.to_le_bytes();
        prop_assert_eq!(bytes.get(..4), Some(head.as_slice()));
    }

    #[test]
    fn items_are_in_order(loops in proptest::option::of(any::<u16>()), global in any::<bool>(), clear in proptest::option::of(any::<u8>())) {
        let shown = [Shown { left: 0, top: 0, delay: 3, disposal: 0, clear }];
        let colors = [0xff01_0203];
        let items = items(Header { shown: &shown, loops, global: global.then_some((&colors, 0)) });
        prop_assert!(items.windows(2).all(|pair| pair[0].id < pair[1].id));
        prop_assert_eq!(items.len(), [true, true, global, global, clear.is_some()].into_iter().filter(|&present| present).count());
    }

    #[test]
    fn a_dimension_round_trips(guid in any::<[u8; 16]>()) {
        if let Some(dimension) = Dimension::of(guid) {
            prop_assert_eq!(dimension.guid(), guid);
        }
        prop_assert_eq!(Dimension::of(Dimension::Time.guid()), Some(Dimension::Time));
        prop_assert_eq!(Dimension::of(Dimension::Page.guid()), Some(Dimension::Page));
    }

    #[test]
    fn each_origin_counts_its_own_dimension(count in 1_u32..9, index in 0_u32..12) {
        for origin in [Origin::Memory, Origin::Still, Origin::Gif(count)] {
            prop_assert!(matches!(origin.count(origin.dimension()), Count::Frames(_)));
        }
        let selected = Origin::Gif(count).select(Dimension::Time, index);
        prop_assert_eq!(selected == Selected::Failed, index >= count);
    }
}
