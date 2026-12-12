//! DC の状態の所有権の試験。

use super::{Bitmap, Device, Format, Gdi, Object, Surface};
use crate::win::gdi::surface::Rgb;

/// SaveDC の積み場は DC のオブジェクトの中にあり、RestoreDC は深さの規則と
/// ビットマップの持ち主を一緒に戻す。
#[test]
fn saved_states_restore_bitmap_owner() {
    let mut gdi = Gdi::default();
    let initial = gdi.new_dc(Surface::Bitmap(gdi.default_bitmap()), None);
    let dc = gdi.insert(Object::Dc(initial)).expect("DC を登録できる");
    let device = Device { width: 1, height: 1, format: Format::Mono, pixels: vec![Rgb { red: 0, green: 0, blue: 0 }] };
    let bitmap = gdi.insert(Object::Bitmap(Bitmap::Device(device), None)).expect("ビットマップを登録できる");

    // ビットマップを選んだ状態を保存し、既定のビットマップへ替える。
    let stock = gdi.default_bitmap();
    let other = gdi.insert(Object::Dc(gdi.new_dc(Surface::Bitmap(stock), None))).expect("別の DC");
    assert_eq!(gdi.select_bitmap(dc, bitmap), Some(stock));
    assert_eq!(gdi.save_dc(dc), Some(1));
    assert_eq!(gdi.select_bitmap(dc, stock), Some(bitmap));
    assert_eq!(gdi.owner(stock), None);
    assert_eq!(gdi.select_bitmap(other, bitmap), None);
    for level in [0, 2, -2, i32::MIN, i32::MAX] {
        assert_eq!(gdi.restore_dc(dc, level), Some(false));
        assert_eq!(gdi.owner(bitmap), Some(dc));
        assert_eq!(gdi.dc_ref(dc).and_then(super::DcState::bitmap), Some(stock));
    }

    // 一つ戻ると選んでいたビットマップの持ち主も戻る。戻した深さは積み場から消える。
    assert_eq!(gdi.restore_dc(dc, -1), Some(true));
    assert_eq!(gdi.owner(bitmap), Some(dc));
    assert_eq!(gdi.restore_dc(dc, -1), Some(false));

    // 二段の保存では、正の数は絶対の深さ。1 へ戻ると上は全部捨てる。
    assert_eq!(gdi.save_dc(dc), Some(1));
    gdi.dc_state_mut(dc).expect("DC がある").attributes.text = 0x1122;
    assert_eq!(gdi.save_dc(dc), Some(2));
    gdi.dc_state_mut(dc).expect("DC がある").attributes.text = 0x3344;
    assert_eq!(gdi.restore_dc(dc, 1), Some(true));
    assert_eq!(gdi.dc(dc).expect("DC がある").attributes.text, 0);
    assert_eq!(gdi.restore_dc(dc, 2), Some(false));

    assert_eq!(gdi.save_dc(dc), Some(1));
    assert_eq!(gdi.select_bitmap(dc, stock), Some(bitmap));
    gdi.retire_dc(dc);
    assert_eq!(gdi.select_bitmap(other, bitmap), Some(stock));
    assert_eq!(gdi.owner(bitmap), Some(other));
}

#[test]
fn restore_checks_references_before_consuming_the_stack() {
    let mut gdi = Gdi::default();
    let dc = gdi.insert(Object::Dc(gdi.new_dc(Surface::Bitmap(gdi.default_bitmap()), None))).expect("DC");
    let brush = gdi.insert(Object::Brush(super::Brush::Solid(Rgb { red: 1, green: 2, blue: 3 }))).expect("ブラシ");
    let old = std::mem::replace(&mut gdi.dc_state_mut(dc).expect("DC").brush, brush);
    assert_eq!(gdi.save_dc(dc), Some(1));
    gdi.dc_state_mut(dc).expect("DC").brush = old;
    assert!(gdi.brush_in_use(brush));
    // 内部の参照が壊れていても、途中まで復元しない。
    let removed = gdi.remove(brush).expect("ブラシ");
    assert_eq!(gdi.restore_dc(dc, 1), Some(false));
    assert_eq!(gdi.dc_ref(dc).expect("DC").brush, old);
    gdi.objects.insert(brush, removed);
    assert_eq!(gdi.restore_dc(dc, 1), Some(true));
    assert_eq!(gdi.dc_ref(dc).expect("DC").brush, brush);
}

/// kikizake GDI.ROP2.TRUTH と 0 の特例。下位 4 ビットに P,D の全組を並べる。
#[test]
fn exhaustive_rop2_truth_table() {
    for mode in 0u32..=16 {
        let nibble = mode.wrapping_sub(1) & 15;
        assert_eq!(super::draw::rop2(mode, 0xcccc_cccc, 0xaaaa_aaaa), nibble.wrapping_mul(0x1111_1111));
    }
}
