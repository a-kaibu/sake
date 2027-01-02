//! 図形の並びの証明。

use super::{Figure, Lines, Primitive};

/// 扇は最初の頂点から、並びは重ならず、帯は一つずつずれて奇数番だけ初めの二つが入れ替わる。並びの三角形の頂点は番号の順に隙間なく続く。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_primitive_corners() {
    let index: usize = kani::any();
    kani::assume(index < 1 << 30);
    let [a, b, c] = Primitive::List.numbers(index);
    assert!(a == index * 3 && b == a + 1 && c == a + 2);
    let [a, b, c] = Primitive::Strip.numbers(index);
    assert!(c == index + 2 && a + b == 2 * index + 1 && (a < b) == (index % 2 == 0) && a < c && b < c);
    let [a, b, c] = Primitive::Fan.numbers(index);
    assert!(a == 0 && b == index + 1 && c == index + 2);
    let [a, b] = Lines::List.numbers(index);
    assert!(a == index * 2 && b == a + 1);
    let [a, b] = Lines::Strip.numbers(index);
    assert!(a == index && b == index + 1);
}

/// 図形の頂点の数は、三角形の並びなら個数の三倍、帯と扇なら個数に二を足した数、線の並びなら二倍、帯なら一を足した数、点なら個数で、32 ビットに収まらないときだけ拒む。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_vertex_counts() {
    let count: u32 = kani::any();
    let (kind, wanted) = match kani::any::<u8>() % 6 {
        0 => (Figure::Triangles(Primitive::List), u64::from(count) * 3),
        1 => (Figure::Triangles(Primitive::Strip), u64::from(count) + 2),
        2 => (Figure::Triangles(Primitive::Fan), u64::from(count) + 2),
        3 => (Figure::Lines(Lines::List), u64::from(count) * 2),
        4 => (Figure::Lines(Lines::Strip), u64::from(count) + 1),
        _ => (Figure::Points, u64::from(count)),
    };
    match kind.vertices(count) {
        Some(vertices) => assert_eq!(u64::from(vertices), wanted),
        None => assert!(wanted > u64::from(u32::MAX)),
    }
}
