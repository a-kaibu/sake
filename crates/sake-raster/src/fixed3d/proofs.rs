//! 固定の機能の三次元の描画の、頂点・色・形式の計算の Kani の証明。

use super::blend::product;
use super::block::{Block, mixed, mixed_alpha, texel, widened};
use super::clip::fan;
use super::color::{bounded, byte, bytes, color, each_byte, quantized, share};
use super::shape::Shape;
use super::pixel::Grain;
use super::mip::{Mips, PARTS};
use super::plane::paired;
use super::texgen::{Coordinates, Stray, volume};
use super::texture::{Address, Filter};
use super::triangle::turned;
use super::layout::Layout;
use super::vertex::Values;
use super::pixel::{Compare, Stencil, StencilOp};

/// 8 ビットの値は割合にして戻しても、少ない桁へ丸めても、一番近い整数。色の語は段に分かれる。
#[kani::proof]
#[kani::unwind(5)]
fn fixed3d_bytes_return() {
    let value: u8 = kani::any();
    let part = share(value);
    assert!((0.0..=1.0).contains(&part));
    assert_eq!(byte(part), value);
    let bits: u32 = kani::any();
    kani::assume((1..=8).contains(&bits));
    let most = (1u32 << bits) - 1;
    assert_eq!(quantized(part, bits), (u32::from(value) * most + 127) / 255);
    let word: u32 = kani::any();
    let [red, green, blue, alpha] = bytes(word);
    assert_eq!(u32::from_be_bytes([alpha, red, green, blue]), word);
    assert_eq!(color(word), [red, green, blue, alpha].map(share));
}

/// どの単精度の値も 0 から 1 で止まり、間の値は変わらず、NaN は 0。
#[kani::proof]
#[kani::unwind(1)]
fn fixed3d_bounds() {
    let value = f32::from_bits(kani::any());
    let made = bounded(value);
    assert!((0.0..=1.0).contains(&made));
    assert!(!(0.0..=1.0).contains(&value) || made == value);
    assert!(!value.is_nan() || made == 0.0);
    assert_eq!(u32::from(byte(value)), quantized(value, 8));
    let [first, second, third, fourth] = each_byte([value, 1.0, 0.0, value]);
    assert!(first == byte(value) && second == 255 && third == 0 && fourth == byte(value));
}

/// 塊の色とアルファの間の値は両端の間にあり、番号 0 と 1 は端。塊の画素の番号は並びの順の桁。
#[kani::proof]
#[kani::unwind(5)]
fn fixed3d_blocks() {
    let word: u16 = kani::any();
    let [red, green, blue] = widened(word);
    assert!(red <= 255 && green <= 255 && blue <= 255);
    assert_eq!((red >> 3 << 11) | (green >> 2 << 5) | (blue >> 3), u32::from(word));
    let (a, b) = (u32::from(kani::any::<u8>()), u32::from(kani::any::<u8>()));
    let (index, four) = (kani::any::<u32>() % 4, kani::any());
    let made = mixed(index, four, a, b);
    match index {
        0 => assert_eq!(made, a),
        1 => assert_eq!(made, b),
        _ => assert!(made <= a.max(b) && (made + 1 >= a.min(b) || (index == 3 && !four && made == 0))),
    }
    let code = kani::any::<u32>() % 8;
    let alpha = mixed_alpha(code, a, b);
    if code < 6 || a > b {
        assert!((a.min(b)..=a.max(b)).contains(&alpha));
    } else {
        assert_eq!(alpha, if code == 6 { 0 } else { 255 });
    }
}

/// Direct3D 8 の Clear の色の段: 丸めた段と元の比の差は半分の刻みまで。両端は両端へ行く。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_clear_channels() {
    let channel: u8 = kani::any();
    let bits: u32 = kani::any();
    kani::assume((1..=6).contains(&bits));
    let most = (1u32 << bits) - 1;
    let made = quantized(share(channel), bits);
    assert!(made <= most);
    assert!((u32::from(channel) * most).abs_diff(made * 255) <= 127);
}

/// 8 バイトの塊は 8 バイトの種類だけで読め、16 バイトの塊はどの種類でも読める。
#[kani::proof]
#[kani::unwind(5)]
fn fixed3d_block_texels() {
    let raw: [u8; 16] = kani::any();
    let kind: Block = kani::any();
    let at = kani::any::<u8>() % 16;
    let place = u32::from(at);
    assert!(texel(kind, &raw, place).is_some());
    assert_eq!(texel(kind, &raw[..8], place).is_some(), kind.size() == 8);
    let [_, _, _, alpha] = texel(Block::Listed, &raw, place).unwrap_or_default();
    let half = raw[usize::from(at / 2)] >> (at % 2 * 4) & 15;
    assert_eq!(alpha, half * 17);
}

/// どの番号も並びの中へ写り、中の番号は変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn fixed3d_addresses() {
    let len = i32::from(kani::any::<u8>()) + 1;
    let index = i32::from(kani::any::<i16>());
    let Some(address) = Address::of(kani::any()) else { return };
    match address.index(index, len) {
        Some(made) => {
            assert!((0..len).contains(&made));
            assert!(!(0..len).contains(&index) || made == index);
            assert!(address != Address::Wrap || (made - index) % len == 0);
        }
        None => assert!(address == Address::Border && !(0..len).contains(&index)),
    }
}

/// 一揃いは渡した値を渡した所に持つ。
#[kani::proof]
#[kani::unwind(53)]
fn fixed3d_values() {
    let word = || f32::from(kani::any::<i16>());
    let (z, rhw, fog) = (word(), word(), word());
    let (diffuse, specular) = ([word(), word(), word(), word()], [word(), word(), word(), word()]);
    let mut sets = [[0.0; 5]; 8];
    let stage = usize::from(kani::any::<u8>());
    let own = [word(), word(), word(), word(), word()];
    if let Some(set) = sets.get_mut(stage) {
        *set = own;
    }
    let made = Values::new((z, rhw), fog, (diffuse, specular), sets);
    assert_eq!((made.depth(), made.rhw(), made.fog()), (z, rhw, fog));
    assert_eq!((made.diffuse(), made.specular()), (diffuse, specular));
    let [u, v, q, third, fourth] = if stage < 8 { own } else { [0.0; 5] };
    assert_eq!((made.coordinates_of(stage), made.third_of(stage), made.fourth_of(stage)), ([u, v, q], third, fourth));
}

/// 頂点のバイト数は、位置と印のある欄と、二つの桁ごとの座標の数の和。
#[kani::proof]
#[kani::unwind(10)]
fn fixed3d_layouts() {
    let fvf: u32 = kani::any();
    if let Some(layout) = Layout::of(fvf) {
        let sets = fvf >> 8 & 15;
        assert!(sets <= 8 && layout.is_placed() == (fvf & 0xF00F == 4));
        let weights = (fvf & 0xE).saturating_sub(4) / 2;
        assert_eq!(layout.weights(), weights);
        let mut words = if layout.is_placed() { 4 } else { 3 + weights };
        words += (fvf >> 4 & 1) * 3 + (fvf >> 5 & 1) + (fvf >> 6 & 1) + (fvf >> 7 & 1);
        for set in 0..sets {
            words += (fvf >> (16 + 2 * set) & 3) + 2 - 4 * u32::from(fvf >> (16 + 2 * set) & 3 == 3);
        }
        assert_eq!(layout.bytes(), 4 * words);
    }
}

/// 扇は多角形の頂点より二つ少ない三角形で、一つ目の頂点を分け合う。
#[kani::proof]
#[kani::unwind(40)]
fn fixed3d_fans() {
    assert_eq!(fan(&[0, 1, 2, 3, 4]), [[0, 1, 2], [0, 2, 3], [0, 3, 4]]);
    assert!(fan(&[0, 1]).is_empty());
}

/// 回しても並びの向きは同じで、初めの頂点より小さい頂点は無く、同じ値なら回さない。
#[kani::proof]
#[kani::unwind(26)]
fn fixed3d_turns() {
    let keys: [i16; 3] = kani::any();
    let [a, b, c] = [0usize, 1, 2];
    let made = turned([a, b, c], |at| keys[*at]);
    assert!([[a, b, c], [b, c, a], [c, a, b]].contains(&made));
    assert!(keys.iter().all(|key| *key >= keys[made[0]]));
    assert!(keys[made[0]] != keys[0] || made == [a, b, c]);
}

/// 対角の行列の行列式は対角の積で、二つの列を入れ替えると符号が変わり、同じ列が二つなら 0。
#[kani::proof]
#[kani::unwind(5)]
fn fixed3d_volumes() {
    let word = || f64::from(kani::any::<i8>());
    let (x, y) = (word(), word());
    let [a, b, c, d] = [[x, 0.0, 0.0, 0.0], [0.0, y, 0.0, 0.0], [0.0, 0.0, 2.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    assert_eq!(volume([a, b, c, d]), x * y * 2.0);
    assert_eq!(volume([b, a, c, d]), -(x * y * 2.0));
    assert_eq!(volume([a, a, c, d]), 0.0);
}

/// 8 ビットの値と割合の積は、値の 256 倍を超えず、割合が全部なら値の 256 倍に 1 足りないまで。
#[kani::proof]
#[kani::unwind(1)]
fn fixed3d_products() {
    let (value, part): (u8, u8) = kani::any();
    let made = product(value, part, false);
    let whole = i32::from(value) * 256;
    assert_eq!(product(value, part, true), whole);
    assert_eq!(made, i32::from(value) * i32::from(part) * 257 / 256);
    assert!((0..=whole).contains(&made));
}

/// 形の頂点の数は、収まる限り形ごとの式。
#[kani::proof]
#[kani::unwind(4)]
fn fixed3d_shapes() {
    let count = u32::from(kani::any::<u16>());
    let made = |code| Shape::of(code).map(|shape| shape.vertices(count));
    assert_eq!([made(1), made(2), made(3)], [Some(count), Some(2 * count), Some(count + 1)]);
    assert_eq!([made(4), made(5), made(6)], [Some(3 * count), Some(count + 2), Some(count + 2)]);
    assert_eq!([made(0), made(7)], [None, None]);
    let shape = Shape::of(kani::any());
    assert!(shape.is_none_or(|shape| shape.vertices(u32::MAX) == u32::MAX));
}

/// 奥行の整数は桁に収まり、両端は両端へ行く。
#[kani::proof]
#[kani::unwind(1)]
fn fixed3d_depths() {
    let z = f32::from_bits(kani::any());
    assert!(Grain::Sixteen.depth(z) <= 0xFFFF && Grain::TwentyFour.depth(z) <= 0xFF_FFFF);
    if z >= 1.0 {
        assert_eq!((Grain::Sixteen.depth(z), Grain::TwentyFour.depth(z)), (0xFFFF, 0xFF_FFFF));
    }
    if z.is_nan() || z <= 0.0 {
        assert_eq!((Grain::Sixteen.depth(z), Grain::TwentyFour.depth(z)), (0, 0));
    }
}

/// 形ごとの点・線・三角形の番号の並び。使わない形は空。
#[kani::proof]
#[kani::unwind(74)]
fn fixed3d_pieces() {
    let order = [0, 1, 2, 3, 4];
    assert_eq!(Shape::Points.points(&order), order);
    assert_eq!(Shape::Lines.edges(&order), [[0, 1], [2, 3]]);
    assert_eq!(Shape::LineStrip.edges(&order), [[0, 1], [1, 2], [2, 3], [3, 4]]);
    assert_eq!(Shape::Triangles.faces(&order), [[0, 1, 2]]);
    assert_eq!(Shape::Strip.faces(&order), [[0, 1, 2], [1, 3, 2], [2, 3, 4]]);
    assert_eq!(Shape::Fan.faces(&order), [[1, 2, 0], [2, 3, 0], [3, 4, 0]]);
    assert!(Shape::Fan.faces(&[]).is_empty());
    assert!(Shape::Fan.points(&order).is_empty() && Shape::Fan.edges(&order).is_empty() && Shape::LineStrip.faces(&order).is_empty());
}

/// 二つの段の作り方の全ての組で、無い組は、行列があっても通さず、座標を作るか行列を通す初めの段で決まる値を読む。
#[kani::proof]
#[kani::unwind(4)]
fn fixed3d_strays() {
    let count = kani::any::<u32>() % 9;
    let words = || (kani::any::<u32>() % 4, kani::any::<u32>() % 8, kani::any::<bool>());
    let of = |(origin, set, moved): (u32, u32, bool)| Coordinates::of(super::texgen::CoordinateCodes { index: origin << 16 | set, flags: if moved { 2 } else { 0 } }, [0.0; 16]);
    let (a, b) = (words(), words());
    let made = of(a).zip(of(b));
    assert!(made.is_some());
    let Some((ahead, last)) = made else { return };
    assert_eq!(ahead.strays(count), a.0 == 0 && a.1 >= count);
    let works = |(origin, set, moved): (u32, u32, bool)| origin != 0 || moved && set < count;
    match Stray::of([ahead, last].into_iter(), count) {
        Stray::Zero => assert!(!works(a) && !works(b)),
        Stray::First => assert!(works(a) || works(b) && b.0 == 0),
        Stray::Made(_) => assert!(!works(a) && b.0 != 0),
    }
}

/// 全ての画素と描く先の始まりで、足跡の 2 画素は、描く先の偶数番目からの組で、その画素を含む。
#[kani::proof]
#[kani::unwind(1)]
fn fixed3d_pairs() {
    let (at, base): (u16, u16) = (kani::any(), kani::any());
    let (first, place) = (paired(at, base), f32::from(at) + 0.5);
    let whole = u32::from(at) + u32::from(base);
    assert!(first == if whole % 2 == 0 { place } else { place - 1.0 });
}

/// 段の間のどの位置でも、読む段は在る段で、混ぜるなら次の段も在る。混ぜる割合は一つの段だけを読む端の値を取らない。
#[kani::proof]
#[kani::unwind(1)]
fn fixed3d_seats() {
    let (place, least): (f32, u8) = (kani::any(), kani::any());
    let last = kani::any::<u8>() % 16;
    let mips = Mips { filter: Filter::Linear, blends: kani::any(), bias: 0.0, least: f32::from(least), last };
    let seat = mips.settled(place);
    let last = usize::from(last);
    assert!(seat.level <= last && (seat.part == 0 || seat.level < last && mips.blends));
    assert!(seat.part < PARTS && !matches!(seat.part, 1..4 | 29..));
    assert!(seat.level >= usize::from(least).min(last));
    assert!(seat.shrunk || seat.level == 0 && seat.part == 0);
}

/// ステンシルは書く桁の外を変えず、両方の試験に通ったときだけ通す。
#[kani::proof]
#[kani::unwind(4)]
fn stencil_keeps_the_unwritten_bits() {
    let ops = [(); 3].map(|()| StencilOp::of(kani::any::<u32>() % 8 + 1).unwrap_or(StencilOp::Keep));
    let compare = Compare::of(kani::any::<u32>() % 8 + 1).unwrap_or(Compare::Always);
    let test = Stencil { compare, reference: kani::any(), mask: kani::any(), write: kani::any(), then: ops };
    let (old, near): (u8, bool) = (kani::any(), kani::any());
    let (passed, made) = test.applied(old, near);
    assert!(made & !test.write == old & !test.write);
    assert!(passed == (near && compare.holds(test.reference & test.mask, old & test.mask)));
}
