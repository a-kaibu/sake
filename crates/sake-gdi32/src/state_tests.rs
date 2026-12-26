//! DC の状態の所有権の試験。

use crate::colorref::ColorRef;
use super::{Bitmap, Device, Format, Gdi, Hgdi, Object, Surface};
use sake::win::args::Hwnd;
use crate::surface::{Region, Rgb};

/// 黒い 1 画素の白黒のビットマップ。
fn dot() -> Device {
    Device { width: 1, height: 1, format: Format::Mono, pixels: vec![Rgb { red: 0, green: 0, blue: 0 }], spare: super::Spare::Zero }
}

/// SaveDC の積み場は DC のオブジェクトの中にあり、RestoreDC は深さの規則と
/// ビットマップの持ち主を一緒に戻す。
#[test]
fn saved_states_restore_bitmap_owner() {
    let mut gdi = Gdi::default();
    let initial = gdi.new_dc(Surface::Bitmap(gdi.default_bitmap()), None);
    let dc = gdi.insert(Object::Dc(initial)).expect("DC を登録できる");
    let bitmap = gdi.insert(Object::Bitmap(Bitmap::Device(dot()), None)).expect("ビットマップを登録できる");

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
    gdi.dc_state_mut(dc).expect("DC がある").attributes.text = ColorRef::new(0x1122);
    assert_eq!(gdi.save_dc(dc), Some(2));
    gdi.dc_state_mut(dc).expect("DC がある").attributes.text = ColorRef::new(0x3344);
    assert_eq!(gdi.restore_dc(dc, 1), Some(true));
    assert_eq!(gdi.dc(dc).expect("DC がある").attributes.text, ColorRef::new(0));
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
    let brush = gdi.insert(Object::Brush(super::Brush::Solid(ColorRef::of(Rgb { red: 1, green: 2, blue: 3 })))).expect("ブラシ");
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

/// 参照側は各 DC をビットマップの列だけで表す。末尾は現在、それ以前は保存した順、
/// 空列は破棄済み。持ち主の表を置かず、予約の有無は毎回この列から求める。
#[test]
fn exhaustive_dc_bitmap_lifetimes() {
    #[derive(Clone, Copy, Debug)]
    enum Op {
        Select(usize),
        Save,
        Restore(i32),
        Delete,
    }

    const OPS: [Op; 7] = [Op::Select(0), Op::Select(1), Op::Select(2), Op::Save, Op::Restore(1), Op::Restore(-1), Op::Delete];
    // 2 DC × 7 操作の長さ 5 の全列。共通の先頭部分は一度だけ実行し、
    // 枝を戻るときは操作した DC とビットマップの予約だけを元に戻す。
    fn visit(
        gdi: &mut Gdi,
        dcs: [Hgdi; 2],
        bitmaps: [Hgdi; 3],
        histories: &mut [Vec<Hgdi>; 2],
        trace: &mut Vec<(usize, Op)>,
    ) {
        let [stock, a, b] = bitmaps;
        let owners = [gdi.owner(a), gdi.owner(b)];
        for (i, dc) in dcs.into_iter().enumerate() {
            let before = gdi.get(dc).cloned();
            let saved = histories[i].clone();
            for op in OPS {
                trace.push((i, op));
                match op {
                    Op::Select(slot) => {
                        let bitmap = bitmaps[slot];
                        let conflict = bitmap != stock && histories[i ^ 1].contains(&bitmap);
                        let expected = if conflict { None } else {
                            histories[i].last_mut().map(|old| std::mem::replace(old, bitmap))
                        };
                        assert_eq!(gdi.select_bitmap(dc, bitmap), expected, "{trace:?}");
                    }
                    Op::Save => {
                        let history = &mut histories[i];
                        let expected = history.last().copied().map(|current| {
                            let depth = u32::try_from(history.len()).expect("長さは 5 以下");
                            history.push(current);
                            depth
                        });
                        assert_eq!(gdi.save_dc(dc), expected, "{trace:?}");
                    }
                    Op::Restore(level) => {
                        let history = &mut histories[i];
                        let expected = match history.len() {
                            0 => None,
                            1 => Some(false),
                            _ => {
                                if level == 1 { history.truncate(1); } else { history.pop(); }
                                Some(true)
                            }
                        };
                        assert_eq!(gdi.restore_dc(dc, level), expected, "{trace:?}");
                    }
                    Op::Delete => {
                        histories[i].clear();
                        gdi.retire_dc(dc);
                    }
                }
                for (handle, history) in dcs.into_iter().zip(histories.iter()) {
                    assert_eq!(gdi.is_dead_dc(handle), history.is_empty(), "{trace:?}");
                    if history.is_empty() {
                        assert!(gdi.get(handle).is_none(), "{trace:?}");
                    } else {
                        let Some(Object::Dc(obj)) = gdi.get(handle) else { panic!("{trace:?}") };
                        let actual = obj.saved.iter().chain([&obj.state]).map(|s| s.surface);
                        assert!(actual.eq(history.iter().copied().map(Surface::Bitmap)), "{trace:?}");
                    }
                }
                assert_eq!(gdi.owner(stock), None, "{trace:?}");
                for bitmap in [a, b] {
                    assert!(gdi.bitmap(bitmap).is_some(), "{trace:?}");
                    let owner = histories.iter().position(|h| h.contains(&bitmap)).map(|n| dcs[n]);
                    assert_eq!(gdi.owner(bitmap), owner, "{trace:?}");
                }
                if trace.len() < 5 {
                    visit(gdi, dcs, bitmaps, histories, trace);
                }
                trace.pop();
                histories[i].clone_from(&saved);
                if let Some(obj) = &before {
                    gdi.objects.insert(dc, obj.clone());
                    gdi.dead_dcs.remove(&dc);
                }
                for (bitmap, owner) in [a, b].into_iter().zip(owners) {
                    gdi.set_owner(bitmap, owner);
                }
            }
        }
    }

    let mut gdi = Gdi::default();
    let stock = gdi.default_bitmap();
    let dcs = [(); 2].map(|()| gdi.insert(Object::Dc(gdi.new_dc(Surface::Bitmap(stock), None))).expect("DC"));
    let [a, b] = [(); 2].map(|()| {
        gdi.insert(Object::Bitmap(Bitmap::Device(dot()), None)).expect("ビットマップ")
    });
    let mut histories = [vec![stock], vec![stock]];
    visit(&mut gdi, dcs, [stock, a, b], &mut histories, &mut Vec::with_capacity(5));
}

/// kikizake GDI.ROP2.TRUTH と 0 の特例。下位 4 ビットに P,D の全組を並べる。
#[test]
fn exhaustive_rop2_truth_table() {
    for mode in 0u32..=16 {
        let nibble = mode.wrapping_sub(1) & 15;
        assert_eq!(super::draw::rop2(mode, 0xcccc_cccc, 0xaaaa_aaaa), nibble.wrapping_mul(0x1111_1111));
    }
}

/// 描く先を移せるのはウィンドウの DC だけで、移しても選んだものは変わらない。
#[test]
fn only_window_dcs_are_aimed() {
    let mut gdi = Gdi::default();
    let (first, second) = (Hwnd(0x1_0001), Hwnd(0x1_0002));
    let dc = gdi.window_dc(first, None).unwrap();
    gdi.dc_state_mut(dc).unwrap().remap(|map| map.set_origin(sake_raster::gdi::map::Side::Viewport, sake_raster::geom::Point { x: 3, y: 4 }));
    assert_eq!(gdi.aim(dc, second, Some(Region::default())), Some(()));
    assert_eq!(gdi.window_of(dc), Some(second));
    let state = gdi.dc_ref(dc).unwrap();
    assert_eq!((state.place().map().origin(sake_raster::gdi::map::Side::Viewport), state.system.clone()), (sake_raster::geom::Point { x: 3, y: 4 }, Some(Region::default())));
    let screen = gdi.screen_dc().unwrap();
    assert_eq!(gdi.aim(screen, second, None), None);
    assert!(gdi.is_screen(screen));
}
