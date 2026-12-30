use proptest::prelude::*;
use sake_geom::{Size, Span};
use sake_mem::guest::Va;

use super::{Drafted, Pixels};
use crate::image::{Direction, Image};
use crate::pixel::Store;
use crate::texture::upload::Elements;
use crate::view::testing::Host;

const RGBA: u32 = 0x1908;
const UNSIGNED_BYTE: u32 = 0x1401;

fn image(width: u32, height: u32) -> Image {
    Image::new(Size { width: i32::try_from(width).unwrap(), height: i32::try_from(height).unwrap() }, Elements { format: RGBA, kind: UNSIGNED_BYTE }, Direction::Draw, crate::format::Number::new(1).unwrap().format().kind).unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// 行は置いたバイトのまま読め、途中で切れれば、その前の組の倍数のバイトと失敗になる。
    #[test]
    fn rows_come_back_and_stop_at_the_end(width in 1_u32..6, group in 1_u32..5) {
        let image = image(width, 1);
        let mut host = Host::new();
        let len = usize::try_from(width).unwrap().checked_mul(4).unwrap();
        let bytes: Vec<u8> = (1..=u8::MAX).take(len).collect();
        host.place(Va::new(0x100), &bytes);
        let piece = image.piece(&Store::START, 0, Span { start: 0, len: width });
        let lines = Pixels::Guest(Store::START, Va::new(0x100), &mut host.view().guest).lines(None, &image).unwrap();
        prop_assert_eq!(&lines.first().unwrap().0, &bytes);
        let mut view = host.view();
        let mut pixels = Pixels::Guest(Store::START, Va::new(0x4fc), &mut view.guest);
        prop_assert_eq!(pixels.store(), Store::START);
        let (held, stopped) = pixels.part(&piece, group).unwrap();
        let groups = 4_u32.checked_div(group).unwrap().checked_mul(group).unwrap();
        prop_assert_eq!(stopped.is_some(), width > 1);
        let reached = if width > 1 { groups } else { 4 };
        prop_assert_eq!(held.len(), usize::try_from(reached).unwrap());
        prop_assert_eq!(pixels.hurried(&piece, &[0]).is_err(), width > 1);
    }

    /// リストを作っていなければ今行い、作っていれば行を取っておく。
    #[test]
    fn a_list_being_made_keeps_the_rows(width in 1_u32..4) {
        let mut host = Host::new();
        prop_assert!(matches!(host.view().drafted(Va::new(0x100), |_| Ok(image(width, 1))).unwrap(), Drafted::Direct(_)));
        host.context.new_list(crate::list::Asked { name: 1, making: 0x1300 }).unwrap();
        prop_assert!(matches!(host.view().drafted(Va::new(0x100), |_| Ok(image(width, 1))).unwrap(), Drafted::Keep(_)));
        prop_assert!(host.view().drafted(Va::new(0x4ff), |_| Ok(image(width, 1))).is_err());
    }
}
