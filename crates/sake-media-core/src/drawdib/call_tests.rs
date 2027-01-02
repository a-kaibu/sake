//! DrawDib の関数の性質。

use proptest::prelude::*;
use sake_ordered::{BTreeMap, BTreeSet};
use sake_winapi::args::{Coord, DrawDib, Extent, Flags, FromArg, Hdc};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Operation, Step};

use super::{Blit, Dibs, DrawDibDraw, Paint, draw_dib_close, draw_dib_open};

#[derive(Default)]
struct Setup {
    memory: BTreeMap<u32, u8>,
    open: BTreeSet<u32>,
    made: u32,
}

impl Setup {
    fn view(&mut self) -> Dibs<'_> {
        Dibs { guest: Guest::sole(&mut self.memory), open: &mut self.open, made: &mut self.made }
    }
}

proptest! {
    /// ハンドルは二度と同じ値を渡さず、開いているものだけが一度閉じる。
    #[test]
    fn prop_handles_open_and_close(count in 1_usize..8) {
        let mut setup = Setup::default();
        let mut given = Vec::new();
        for at in 0..count {
            let answer = draw_dib_open(setup.view(), ()).unwrap();
            prop_assert_eq!(answer.error.is_some(), at == 0);
            prop_assert!(!given.contains(&answer.value));
            given.push(answer.value);
        }
        for handle in given {
            prop_assert_eq!(draw_dib_close(setup.view(), (DrawDib::from_arg(handle),)).unwrap(), Answer::new(1));
            prop_assert!(draw_dib_close(setup.view(), (DrawDib::from_arg(handle),)).is_err());
        }
        prop_assert_eq!(draw_dib_close(setup.view(), (DrawDib::from_arg(0),)).unwrap(), Answer::new(0));
    }

    /// 等倍の写しは、求めた矩形の大きさで、下の行から数えた元を頼む。
    #[test]
    fn prop_the_image_is_painted_as_asked(width in 1_i32..64, height in 1_i32..64, same_dc: bool) {
        let mut setup = Setup::default();
        let header: Vec<u8> = [40_i32, width, height].iter().flat_map(|word| word.to_le_bytes()).collect();
        setup.memory.extend((0x100..).zip(header));
        let handle = draw_dib_open(setup.view(), ()).unwrap().value;
        let flags = Flags::from_arg(if same_dc { 4 } else { 0 });
        let whole = Extent::from_arg(u32::MAX);
        let zero = Coord::from_arg(0);
        let args = (DrawDib::from_arg(handle), Hdc::from_arg(5), zero, zero, whole, whole, Va::new(0x100), Va::new(0), zero, zero, whole, whole, flags);
        let step = DrawDibDraw::start(setup.view(), args).unwrap();
        let blit = Blit { to: sake_geom::Point { x: 0, y: 0 }, size: sake_geom::Size { width, height }, from: sake_geom::Point { x: 0, y: 0 }, source: sake_geom::Size { width, height }, bits: 0x128, header: 0x100 };
        prop_assert_eq!(step, Step::Ask(Paint { dc: 5, set_mode: !same_dc, copy: Some(blit) }, Answer::new(1)));
    }
}
