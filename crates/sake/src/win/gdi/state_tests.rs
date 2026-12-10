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
    gdi.dc_state_mut(dc).expect("DC がある").surface = Surface::Bitmap(bitmap);
    gdi.set_owner(bitmap, Some(dc));
    assert_eq!(gdi.save_dc(dc), Some(1));
    gdi.dc_state_mut(dc).expect("DC がある").surface = Surface::Bitmap(gdi.default_bitmap());
    gdi.set_owner(bitmap, None);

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
}
