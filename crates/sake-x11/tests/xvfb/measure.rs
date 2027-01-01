//! 文字の寸法と、よい大きさの問い合わせの比較。

use super::*;
use super::pixmaps::pixmap;

/// 字の並びの寸法。字形を指すものは、字形の番号と、字形を持つ GC と持たない GC。
fn extents(talk: &mut Talk<'_>) {
    let [font, bare, chosen] = [1, 2, 3].map(|number| talk.id(number));
    let request = talk.request(45, 0).u32(font).u16(5).u16(0).padded(b"fixed");
    talk.send(request);
    for (context, values) in [(bare, &[][..]), (chosen, &[font][..])] {
        let mask = if values.is_empty() { 0 } else { 0x4000 };
        let request = values.iter().fold(talk.request(55, 0).u32(context).u32(talk.root).u32(mask), |request, &value| request.u32(value));
        talk.send(request);
    }
    let texts: [&[u16]; 8] = [&[], &[65], &[65, 66, 67], &[103, 45, 94, 95, 32], &[0, 1, 31, 127, 128], &[256, 300, 65535], &[32, 32], &[224, 200, 126, 39]];
    for (target, text) in [font, bare, chosen].into_iter().flat_map(|target| texts.map(|text| (target, text))) {
        let odd = u8::from(text.len() % 2 == 1);
        let mut request = talk.request(48, odd).u32(target);
        for &code in text {
            let [high, low] = code.to_be_bytes();
            request = request.u8(high).u8(low);
        }
        if odd == 1 {
            request = request.u16(0);
        }
        talk.send(request);
    }
    // 無い字形と、奇数の旗があって字の無い要求。
    for (target, odd) in [(7, 0), (font, 1)] {
        let request = talk.request(48, odd).u32(target);
        talk.send(request);
    }
}

#[test]
fn text_extents_match_xvfb() {
    compare(Order::Little, extents);
    compare(Order::Big, extents);
}

fn best_sizes(talk: &mut Talk<'_>) {
    let root = talk.root;
    pixmap(talk, 1, 24, root, (5, 5));
    let request = talk.request(1, 0).u32(talk.id(2)).u32(talk.root).i16(0).i16(0).u16(9).u16(9).u16(0).u16(2).u32(0).u32(0);
    talk.send(request);
    let (drawables, sizes) = ([talk.root, talk.id(1), talk.id(2), 9], [(0_u16, 0_u16), (1, 1), (3, 7), (5, 33), (17, 17), (31, 3), (32, 32), (33, 5), (100, 100), (1000, 2000), (65535, 65535)]);
    for class in 0..4 {
        for drawable in drawables {
            for (width, height) in sizes {
                let request = talk.request(97, class).u32(drawable).u16(width).u16(height);
                talk.send(request);
            }
        }
    }
}

#[test]
fn best_sizes_match_xvfb() {
    compare(Order::Little, best_sizes);
    compare(Order::Big, best_sizes);
}
