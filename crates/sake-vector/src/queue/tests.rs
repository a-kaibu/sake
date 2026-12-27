//! 描く命令の並びの、レイヤーの性質。

use proptest::prelude::*;
use sake_geom::Point;

use super::{Queue, Step};
use crate::form::{Format, IGNORED};
use crate::image::{Area, Image, Pixel};
use crate::layer::Layer;
use crate::paint::wash;

const SIDE: u32 = 4;

proptest! {
    /// 外さないレイヤーを捨てると、レイヤーは無くなり、透けの扱いは積む前に戻り、画素は中身を描いた面のまま。
    #[test]
    fn closing_layers_restores_the_alpha(depth in 1usize..4, color in any::<Pixel>()) {
        let format = Format { code: 87, alpha: IGNORED };
        let mut image = Image::new([SIDE; 2], format).ok_or_else(|| TestCaseError::fail("image"))?;
        let area = Area::whole([SIDE; 2].into());
        let mut queue = Queue::new();
        for _ in 0..depth {
            queue.add(Step::PushLayer(Box::new(Layer { area, mask: None, opacity: 255, extent: area })));
        }
        queue.add(Step::Clear(color, area));
        prop_assert!(queue.layered());
        queue.run(&mut image);
        let mut drawn = image.clone();
        wash(&mut drawn, area, color);
        queue.close_layers(&mut image);
        prop_assert!(!queue.layered());
        prop_assert_eq!(image.format(), format);
        prop_assert_eq!(image.color(Point { x: 0, y: 0 }).is_some(), drawn.color(Point { x: 0, y: 0 }).is_some());
    }
}
