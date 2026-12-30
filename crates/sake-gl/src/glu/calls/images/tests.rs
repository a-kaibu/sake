use proptest::prelude::*;
use sake_gdi32_core::dc::Hgdi;
use sake_mem::guest::Va;
use sake_ordered::BTreeMap;
use sake_winapi::args::{GlEnum, GlInt};

use super::*;
use crate::driver::Driver;
use crate::driver::tests::{thread, wgl, window};
use crate::held::ContextHandle;

/// GL_RGBA と GL_UNSIGNED_BYTE と GL_TEXTURE_2D と GL_TEXTURE_1D。
const RGBA: u32 = 0x1908;
const BYTES: u32 = 0x1401;
const PLANE: u32 = 0x0de1;
const LINE: u32 = 0x0de0;

/// 文脈を今のものにしたドライバーと、番地 0x1000 からの画像のあるメモリ。
fn ready(image: &[u8]) -> (Driver, BTreeMap<u32, u8>) {
    let (mut driver, aim) = (Driver::default(), window((4, 4)));
    driver.set(aim, 1).unwrap();
    let context = ContextHandle(driver.create(aim).unwrap().value);
    driver.make_current(thread(1), Hgdi(5), aim, context).unwrap();
    let mut memory: BTreeMap<u32, u8> = (0x1000_u32..).zip(image.iter().copied()).collect();
    memory.extend((0x2000..0x2100).map(|at| (at, 0)));
    (driver, memory)
}

proptest! {
    /// 同じ大きさに変えた画像は、元の画像になる。
    #[test]
    fn an_image_scaled_to_its_size_is_copied(width in 1_u32..4, height in 1_u32..4, seed in 0_u8..200) {
        let image: Vec<u8> = (0..width.saturating_mul(height).saturating_mul(4)).map(|at| seed.wrapping_add(at.to_le_bytes()[0])).collect();
        let (mut driver, mut memory) = ready(&image);
        let state = wgl(&mut driver, &mut memory);
        let view = View { current: state.driver.current_state(state.thread), guest: state.guest };
        let (wide, high) = (GlInt(width.cast_signed()), GlInt(height.cast_signed()));
        let asked = (GlEnum(RGBA), wide, high, GlEnum(BYTES), Va::new(0x1000), wide, high, GlEnum(BYTES), Va::new(0x2000));
        prop_assert_eq!(scale_image(view, asked), Ok(DONE));
        let written: Vec<u8> = (0x2000_u32..).take(image.len()).map(|at| memory.get(&at).copied().unwrap()).collect();
        prop_assert_eq!(written, image);
    }

    /// 段は一画素まで作り、文脈の無いスレッドは準備の無い誤りになる。
    #[test]
    fn mipmaps_halve_down_to_one_texel(width in 1_u32..6, red in 0_u8..=255) {
        let image = [red, 0, 0, 255].repeat(crate::number::index(width));
        let (mut driver, mut memory) = ready(&image);
        let line = (GlEnum(LINE), GlInt(4), GlInt(width.cast_signed()), GlEnum(RGBA), GlEnum(BYTES), Va::new(0x1000));
        prop_assert_eq!(build_line(wgl(&mut driver, &mut memory), line), Ok(DONE));
        let plane = (GlEnum(PLANE), GlInt(4), GlInt(width.cast_signed()), GlInt(1), GlEnum(RGBA), GlEnum(BYTES), Va::new(0x1000));
        prop_assert_eq!(build_plane(wgl(&mut driver, &mut memory), plane), Ok(DONE));
        let (context, shared) = driver.current_state(thread(1)).unwrap();
        prop_assert_eq!(context.ask_error(), None);
        let _ = shared;
        let nobody = build_plane(wgl(&mut Driver::default(), &mut memory), plane);
        prop_assert_eq!(nobody, Ok(Answer::new(Refusal::Unready.code())));
    }
}
