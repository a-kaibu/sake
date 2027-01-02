use proptest::prelude::*;
use sake_gdi32_core::dc::{Hgdi, Lent};
use sake_raster::geom::Size;
use sake_winapi::guest::Va;

use super::window::Frame;
use super::{Hold, Image, Pixels};
use crate::d3d9::surface::Shape;

/// D3DFMT_A8R8G8B8・X8R8G8B8・R5G6B5・DXT1 と、知らない形式。
const FORMATS: [u32; 5] = [21, 22, 23, 0x3154_5844, 7];

/// 小さい一辺と境の一辺が混ざる形。
fn shape() -> impl Strategy<Value = Shape> {
    let edge = || prop_oneof![1u32..20, Just(0x1_0000u32), Just(0xFFFF)];
    (prop::sample::select(FORMATS.to_vec()), 0u32..4, edge(), edge()).prop_map(|(format, pool, width, height)| {
        // 大きい一辺は片方だけにして、試験のメモリを抑える。
        let height = if width > 20 { 1 } else { height };
        Shape { format, usage: 0, pool, width, height, depth: 1 }
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// ホストに置いた面は、大きさが 16 ビットに収まるときだけ出来て、標本もゲストの領域も持たず、貸していない。
    #[test]
    fn a_hosted_surface_is_blank(shape in shape()) {
        let fits = shape.width <= 0xFFFF && shape.height <= 0xFFFF;
        let made = Image::hosted(shape);
        prop_assert!(made.is_some() <= fits);
        if let Some(image) = made {
            prop_assert_eq!((image.memory(), image.samples(), image.drawn_on(), image.idle()), (None, [0, 0], false, true));
            let mut image = image;
            prop_assert!(image.pixels.host_mut().is_some());
        }
    }

    /// 貸し方の移り変わり: Lock は解くと戻り、DC は Lock の解除では戻らない。
    #[test]
    fn holding_and_releasing(dc in any::<u32>(), bitmap in any::<u32>(), base in any::<u32>()) {
        let shape = Shape { format: 21, usage: 0, pool: 2, width: 4, height: 4, depth: 1 };
        let mut image = Image::new(shape, Pixels::Guest(Va::new(base)));
        prop_assert_eq!(image.memory(), Some(Va::new(base)));
        prop_assert!(image.pixels.host_mut().is_none());
        prop_assert!(image.idle() && !image.release_lock());
        image.hold_locked();
        prop_assert!(!image.idle() && !image.drawn_on());
        prop_assert!(image.release_lock() && image.idle());
        image.hold = Hold::Dc(Lent::new(Hgdi(dc), Hgdi(bitmap)));
        prop_assert!(image.drawn_on() && !image.release_lock() && !image.idle());
    }

    /// 深度の面の標本の組は作ったまま返り、標本を重ねずに描く先以上の大きさのときだけ覆う。
    #[test]
    fn depth_surfaces_cover_smaller_targets(samples in prop_oneof![Just(0u32), 1u32..5], quality in 0u32..3, width in 1u32..9, height in 1u32..9, target in (1u32..9, 1u32..9)) {
        let shape = |width, height| Shape { format: 75, usage: 2, pool: 0, width, height, depth: 1 };
        let image = Image::new(shape(width, height), Pixels::Depth([samples, quality]));
        let (w, h) = target;
        prop_assert_eq!(image.samples(), [samples, quality]);
        prop_assert_eq!(image.memory(), None);
        prop_assert_eq!(image.covers(shape(w, h)), samples == 0 && width >= w && height >= h);
        prop_assert_eq!(image.desc(), image.shape.desc([samples, quality]));
    }
}

proptest! {
    /// 窓の行は 4 × 幅以上の一番小さい 8 の倍数のバイトで、全ての行が入る。
    #[test]
    fn a_window_keeps_every_row(width in 1u32..0x4000, height in 1u32..0x4000) {
        let line = u64::from(width).saturating_mul(4);
        let pitch = line.div_ceil(8).saturating_mul(8);
        let whole = pitch.saturating_mul(u64::from(height));
        let frame = Frame::of(Size { width, height });
        prop_assert_eq!(frame.map(|frame| u64::from(frame.pitch)), u32::try_from(whole).ok().map(|_| pitch));
        prop_assert_eq!(frame.map(|frame| u64::from(frame.bytes())), u32::try_from(whole).ok().map(u64::from));
    }
}
