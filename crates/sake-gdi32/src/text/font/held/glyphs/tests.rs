use super::{GlyphIndex, HeldFont};
use crate::Gdi;
use crate::text::{TextDc, system, sysfont_of};
use sake::run::{CodePage, MachineFont};
use sake::win::gui::machine_fonts;

/// Windows の画素と黒い箱。行は「面;lfHeight;グリフ;箱の幅,高さ,原点の x,y;画素 (x,TA_TOP の y,濃さ) の列」。
/// 白で黒の DIB に ExtTextOutW(ETO_GLYPH_INDEX) した画素と、同じ DC の GetGlyphOutlineW(GGO_METRICS)。
const MEASURED: &str = include_str!("measured.txt");

/// `face` の高さ `height` の ANTIALIASED_QUALITY の論理フォントを持つ。
fn held(gdi: &mut Gdi, face: &str, height: i32) -> Option<HeldFont> {
    let mut logfont = [0u8; 92];
    logfont[0..4].copy_from_slice(&height.to_le_bytes());
    logfont[16..20].copy_from_slice(&400u32.to_le_bytes());
    logfont[23] = 1;
    logfont[26] = 4;
    for (at, unit) in logfont[28..].chunks_mut(2).zip(face.encode_utf16()) {
        at.copy_from_slice(&unit.to_le_bytes());
    }
    gdi.hold_font(&logfont, CodePage::Western)
}

/// 測った全ての字で、黒い箱と、黒い箱の中の画素が Windows と同じで、箱の外に Windows の画素が無いこと。
#[test]
fn the_boxes_and_pixels_are_those_of_windows() {
    let fonts = sake_testkit::machine_fonts().unwrap();
    let list: Vec<MachineFont<'_>> = fonts.iter().map(|(name, bytes)| MachineFont { name, bytes }).collect();
    let mut gdi = Gdi { system: machine_fonts(&list).unwrap(), ..Gdi::default() };
    for line in MEASURED.lines() {
        let mut fields = line.split(';');
        let (face, height, glyph) = (fields.next().unwrap(), fields.next().unwrap().parse().unwrap(), fields.next().unwrap().parse().unwrap());
        let numbers: Vec<i32> = fields.next().unwrap().split(',').map(|n| n.parse().unwrap()).collect();
        let windows: Vec<[i32; 3]> = fields.next().unwrap().split_whitespace().map(|p| p.split(',').map(|n| n.parse().unwrap()).collect::<Vec<_>>().try_into().unwrap()).collect();
        let held = held(&mut gdi, face, height).unwrap();
        let black = gdi.held_glyph_box(held, GlyphIndex(glyph)).unwrap();
        assert_eq!([black.size.width, black.size.height, black.origin.x, black.origin.y], numbers[..], "{face} {height} {glyph}");
        let (system, logical) = sysfont_of(&gdi, TextDc::new(&gdi, "ID3DXFont", held.dc).unwrap()).unwrap();
        let ascent = system::metrics(&gdi.system, system, logical).unwrap().ascent;
        let pixels = gdi.held_glyph_pixels(held, GlyphIndex(glyph)).unwrap();
        let width = usize::try_from(pixels.area.right - pixels.area.left).unwrap();
        let mine: Vec<[i32; 3]> = pixels.levels.iter().enumerate().filter(|(_, level)| **level > 0).map(|(at, level)| {
            let (column, row) = (i32::try_from(at % width).unwrap(), i32::try_from(at / width).unwrap());
            [pixels.area.left + column, pixels.area.top + row + ascent, i32::from(*level)]
        }).collect();
        assert_eq!(mine, windows, "{face} {height} {glyph}");
        gdi.drop_held(held);
    }
}

/// ANTIALIASED_QUALITY でないフォントと、gasp が灰色にせずビットマップも無い大きさは断ること。
#[test]
fn unmeasured_fonts_are_refused() {
    let fonts = sake_testkit::machine_fonts().unwrap();
    let list: Vec<MachineFont<'_>> = fonts.iter().map(|(name, bytes)| MachineFont { name, bytes }).collect();
    let mut gdi = Gdi { system: machine_fonts(&list).unwrap(), ..Gdi::default() };
    let small = held(&mut gdi, "Verdana", -13).unwrap();
    assert_eq!(gdi.held_glyph_box(small, GlyphIndex(36)), None);
    assert_eq!(gdi.held_glyph_pixels(small, GlyphIndex(36)), None);
}
