//! 描画のバッファの問いと呼び出しの数を、素朴な記録と比べる性質。

use sake_winapi::portable::WordOut;
use proptest::prelude::*;
use sake_gdi32_core::surface::{Depth, Layout};
use sake_ordered::BTreeMap;
use sake_raster::geom::{Rect, Size};
use sake_winapi::args::PaintBuffer;
use sake_winapi::guest::{Guest, Va};

use super::{E_FAIL, E_POINTER, Paints, S_OK, init, un_init};
use crate::buffered::queries::{get_bits, get_dc, get_target_dc, get_target_rect};
use crate::buffered::Form;
use crate::buffered::paints::{Buffered, Paint, Surface};
use crate::themes::Themes;

/// 答えを書く番地。
const OUT: u32 = 0x1000;
/// 画素の先頭の番地。
const BITS: u32 = 0x8000;

/// DC の番号だけが違うバッファ。
struct Fake(u32);

impl Surface for Fake {
    fn dc(&self) -> u32 {
        self.0
    }

    fn bits(&self) -> Va {
        Va::new(BITS)
    }

    fn layout(&self) -> Layout {
        Layout::new(Size { width: 7, height: 3 }, Depth::Rgb32).unwrap_or(Layout::EMPTY)
    }
}

fn form() -> impl Strategy<Value = Form> {
    prop_oneof![Just(Form::Compatible), Just(Form::Dib), Just(Form::TopDown), Just(Form::TopDownMono)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 終えていないバッファの DC・写す先・四角・画素の番地は、始めたときのものを答える。
    #[test]
    fn open_buffers_answer_what_they_were_made_with(dc in 1u32.., target in 1u32.., left in -100i32..100, top in -100i32..100, form in form(), handle in 1u32..) {
        let area = Rect { left, top, right: left.saturating_add(7), bottom: top.saturating_add(3) };
        let mut memory: BTreeMap<u32, u8> = (OUT..OUT.saturating_add(64)).map(|at| (at, 0)).collect();
        let (mut themes, mut buffered) = (Themes::default(), Buffered::default());
        buffered.put_back(handle, Paint { target, area, exclude: None, blend: None, form, surface: Fake(dc) });
        prop_assert!(buffered.paint(handle).is_ok_and(|paint| paint.is_some()));
        macro_rules! view {
            () => {
                Paints { guest: Guest::sole(&mut memory), themes: &mut themes, buffered: &mut buffered }
            };
        }
        let paint = (PaintBuffer(handle),);
        prop_assert_eq!(get_dc(view!(), paint).map(|answer| answer.value).ok(), Some(dc));
        prop_assert_eq!(get_target_dc(view!(), paint).map(|answer| answer.value).ok(), Some(target));
        prop_assert_eq!(get_target_rect(view!(), (PaintBuffer(handle), Va::new(OUT))).map(|answer| answer.value).ok(), Some(S_OK));
        let word = |memory: &BTreeMap<u32, u8>, at: u32| u32::from_le_bytes(core::array::from_fn(|index| memory.get(&at.saturating_add(u32::try_from(index).unwrap_or(0))).copied().unwrap_or(0)));
        prop_assert_eq!([0, 4, 8, 12].map(|at| word(&memory, OUT.saturating_add(at)).cast_signed()), [area.left, area.top, area.right, area.bottom]);
        let lent = form.lends_bits();
        let bits = get_bits(view!(), (PaintBuffer(handle), WordOut::narrow(Va::new(OUT.saturating_add(16))), Va::new(OUT.saturating_add(20))));
        prop_assert_eq!(bits.map(|answer| answer.value).ok(), Some(if lent { S_OK } else { E_FAIL }));
        prop_assert_eq!((word(&memory, OUT.saturating_add(16)), word(&memory, OUT.saturating_add(20))), if lent { (BITS, 7) } else { (0, 0) });
        prop_assert_eq!(get_target_rect(view!(), (PaintBuffer(handle), Va::new(0))).map(|answer| answer.value).ok(), Some(E_POINTER));
        prop_assert!(get_dc(view!(), (PaintBuffer(handle.wrapping_add(1).max(1)),)).is_ok() == (handle.wrapping_add(1).max(1) == handle));
    }

    /// BufferedPaintUnInit は、BufferedPaintInit の残りがあるときだけ成功する。
    #[test]
    fn un_init_needs_an_init(calls in prop::collection::vec(any::<bool>(), 0..40)) {
        let mut memory: BTreeMap<u32, u8> = BTreeMap::new();
        let (mut themes, mut buffered) = (Themes::default(), Buffered::<Fake>::default());
        let mut count = 0u32;
        for enters in calls {
            let view = Paints { guest: Guest::sole(&mut memory), themes: &mut themes, buffered: &mut buffered };
            if enters {
                prop_assert_eq!(init(view, ()).map(|answer| answer.value).ok(), Some(S_OK));
                count = count.saturating_add(1);
            } else {
                prop_assert_eq!(un_init(view, ()).map(|answer| answer.value).ok(), Some(if count > 0 { S_OK } else { E_FAIL }));
                count = count.saturating_sub(1);
            }
        }
    }
}
