//! 点の種類の受け取り (`admits`) と、足した多角形の点の数と種類の、全ての値についての性質。規則そのものは guest/gdippath.golden の全ての
//! 並びと `tests` が照らす。

use super::rules::{Path, admits};
use crate::win::gdiplus::objects::Point;
use crate::win::gdiplus::real::Real;
use crate::win::gdiplus::status::Status;

/// 4 点までのどの並びでも止まり、受け取った並びは一点だけか、終わりが直線かベジエの点で、二点目が始まりの点でない。
#[kani::proof]
#[kani::unwind(6)]
fn gdiplus_path_types() {
    let types: [u8; 4] = kani::any();
    let count: usize = kani::any();
    kani::assume(count <= types.len());
    let types = &types[..count];
    if admits(types) {
        assert!(count > 0);
        if let (Some(second), Some(last)) = (types.get(1), types.last()) {
            assert!(second & 7 == 1 || second & 7 == 3);
            assert!(last & 7 == 1 || last & 7 == 3);
        }
    }
}

/// 四点の多角形は、終わりが始めと数として等しければ三点、他は四点で、始めが 0、間が直線、終わりが閉じる直線になる。
#[kani::proof]
#[kani::unwind(6)]
fn gdiplus_path_figures() {
    let points = kani::any::<[[u32; 2]; 4]>().map(|[x, y]| Point { x: Real::from_bits(x), y: Real::from_bits(y) });
    let [first, .., last] = points;
    let mut path = Path::new(kani::any());
    assert!(path.add_polygon(&points) == Status::Ok);
    let around = last.x.equals(first.x) && last.y.equals(first.y);
    match path.nodes.as_slice() {
        [a, b, c] => assert!(around && a.kind == 0 && b.kind == 1 && c.kind == 0x81),
        [a, b, c, d] => assert!(!around && a.kind == 0 && b.kind == 1 && c.kind == 1 && d.kind == 0x81 && d.at == last),
        _ => unreachable!(),
    }
    assert!(path.is_closed());
}
