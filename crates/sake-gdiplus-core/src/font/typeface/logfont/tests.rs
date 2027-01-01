use proptest::prelude::*;
use sake_gdiplus_rules::graphics::{Graphics, Target};
use sake_gdiplus_rules::page::logfont_height;
use sake_gdiplus_rules::status::Status;
use sake_kernel32_core::codepage::CodePage;
use sake_vector::real::Real;
use sake_winapi::args::{GpFont, GpGraphics, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::*;
use crate::font::calls::tests::terminated;
use crate::font::machine::Machine;
use crate::font::typeface::calls::tests::{OUT, World, handle};
use crate::testing::{BASE, Mapped, fault};

const LOG: Va = Va::new(BASE.wrapping_add(8));
const TOLD: Va = Va::new(BASE.wrapping_add(128));
const SHEET: u32 = 0x7000;

/// 名前が `face` の LOGFONT のバイト。
fn logfont(height: i32, weight: u32, marks: [u8; 4], face: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for word in [height.cast_unsigned(), 0, 0, 0, weight, u32::from_le_bytes(marks), 0] {
        bytes.extend(word.to_le_bytes());
    }
    bytes.extend(face);
    bytes
}

/// 測った MS Gothic の族の番号。
fn gothic() -> (usize, Vec<u16>) {
    let machine = Machine::of(CodePage::Western);
    let name: Vec<u16> = "MS Gothic".encode_utf16().collect();
    let Found::Family(index) = machine.find(&name) else { panic!("MS Gothic") };
    (index, name)
}

fn world() -> (World, Mapped) {
    let mut world = World::default();
    world.graphics.insert(SHEET, Graphics::on(Target::Image(1)));
    (world, Mapped::new(&[0; 256]))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// LOGFONT から作ったフォントは、同じ族と書式の LOGFONT を答える。A と W は同じ。
    #[test]
    fn a_logfont_makes_a_font_that_tells_it_back(height in 3_i32..2000, weight in prop_oneof![Just(400_u32), Just(700), 0..1200_u32], italic in 0..2_u8, underline in 0..2_u8, strikeout in 0..2_u8, narrow in any::<bool>()) {
        let (index, name) = gothic();
        let (mut world, mut memory) = world();
        let marks = [italic, underline, strikeout, 1];
        let face: Vec<u8> = if narrow { b"MS Gothic\0".to_vec() } else { terminated(&name) };
        memory.put(LOG.get(), &logfont(height.wrapping_neg(), weight, marks, &face)).unwrap();
        let create = if narrow { create_font_narrow } else { create_font_wide };
        let made = create(world.state(&mut memory), (Hdc(0x10), LOG, OUT)).unwrap();
        prop_assert_eq!(made.value, Status::Ok.code());
        prop_assert_eq!(made.error, Some(Machine::of(CodePage::Western).opened));
        let font = GpFont(handle(&memory));
        let stored = *world.fonts.get(&font.0).unwrap();
        prop_assert_eq!(world.lent.get(&index).copied(), Some(stored.family));
        prop_assert_eq!(stored.size, Real::from_int(height));
        let bold = weight > 550;
        prop_assert_eq!(stored.style & BOLD != 0, bold);
        prop_assert_eq!(stored.style & (ITALIC | UNDERLINE | STRIKEOUT), u32::from(italic).wrapping_mul(ITALIC) | u32::from(underline).wrapping_mul(UNDERLINE) | u32::from(strikeout).wrapping_mul(STRIKEOUT));
        let tell = if narrow { get_log_font_narrow } else { get_log_font_wide };
        prop_assert_eq!(tell(world.state(&mut memory), (font, GpGraphics(SHEET), TOLD)), Ok(answer(Status::Ok)));
        let written = memory.bytes(128, 28).unwrap().to_vec();
        let told_weight = if bold { 700_u32 } else { 400 };
        let expected = logfont(logfont_height(stored.length().em(Graphics::on(Target::Image(1)).page.dots())).cast_signed(), told_weight, [italic, underline, strikeout, written[23]], &[]);
        prop_assert_eq!(written, expected);
        prop_assert_eq!(memory.bytes(156, face.len()), Some(face.as_slice()));
    }

    /// DC と LOGFONT の確かめ: GDI に無い DC は ERROR_INVALID_HANDLE、DC でない物は止まり、読めない LOGFONT は access violation。
    #[test]
    fn a_logfont_needs_a_dc_and_readable_bytes(narrow in any::<bool>(), dc in prop_oneof![Just(0_u32), Just(0x20), 0x30..0x1000_u32]) {
        let (mut world, mut memory) = world();
        let create = if narrow { create_font_narrow } else { create_font_wide };
        let made = create(world.state(&mut memory), (Hdc(dc), LOG, OUT));
        match dc {
            0 => prop_assert_eq!(made, Ok(answer(Status::InvalidParameter))),
            0x20 => prop_assert_eq!(made, Err(Halt::Refused(GdiplusCase::UnmeasuredLogFontDc.into()))),
            _ => {
                let made = made.unwrap();
                prop_assert_eq!((made.value, made.error), (Status::NotTrueTypeFont.code(), Some(WinError::INVALID_HANDLE)));
            }
        }
        prop_assert_eq!(create(world.state(&mut memory), (Hdc(0x10), Va::new(1), OUT)), Err(fault()));
        prop_assert_eq!(create(world.state(&mut memory), (Hdc(0x10), Va::new(0), OUT)), Ok(answer(Status::InvalidParameter)));
        prop_assert!(world.fonts.is_empty());
        let nothing = (GpFont(0), GpGraphics(SHEET), TOLD);
        prop_assert_eq!(get_log_font_narrow(world.state(&mut memory), nothing), Ok(answer(Status::InvalidParameter)));
        prop_assert_eq!(get_log_font_wide(world.state(&mut memory), nothing), Ok(answer(Status::InvalidParameter)));
    }

    /// DC のフォントは、画素の単位の DC の LOGFONT から作る。DC でない物は NotTrueTypeFont で、単位が画素でない DC は止まる。
    #[test]
    fn a_font_is_made_from_the_one_selected_in_a_dc(dc in prop_oneof![Just(0_u32), Just(0x10), Just(0x11), Just(0x20), 0x30..0x1000_u32]) {
        let (mut world, mut memory) = world();
        let made = create_font_from_dc(world.state(&mut memory), (Hdc(dc), OUT));
        match dc {
            0 => prop_assert_eq!(made, Ok(answer(Status::InvalidParameter))),
            0x10 => {
                prop_assert_eq!(made.map(|made| made.value), Ok(Status::Ok.code()));
                let font = GpFont(handle(&memory));
                prop_assert_eq!(world.fonts.get(&font.0).map(|font| font.size), Some(Real::from_int(16)));
            }
            0x11 => prop_assert_eq!(made, Err(Halt::Refused(GdiplusCase::ScaledFontDc.into()))),
            _ => prop_assert_eq!(made.map(|made| made.value), Ok(Status::NotTrueTypeFont.code())),
        }
    }

    /// 高さは、全ての高さを測った族では大きさがそのまま em で、他の族は -3 から -32767 だけ。
    #[test]
    fn a_height_gives_the_measured_em(height in any::<u32>(), default_em in prop_oneof![Just(None), (1..100_u32).prop_map(Some)]) {
        let signed = height.cast_signed();
        let size = signed.unsigned_abs();
        let expected = match default_em {
            None if signed < 0 && (3..=0x7fff).contains(&size) => Selected::Of(size),
            None => Selected::Unmeasured,
            Some(em) if size == 0 => Selected::Of(em),
            Some(_) if size == 0x8000 || size >= 0x1_0000 => Selected::Refused,
            Some(_) => Selected::Of(size.max(2)),
        };
        prop_assert_eq!(em_of(height, default_em), expected);
        prop_assert_eq!(is_bold(height), i64::from(height.wrapping_sub(400).cast_signed()) > 150);
    }
}
