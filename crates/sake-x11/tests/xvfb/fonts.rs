//! 字形とカーソルの比較。

use super::*;

/// 字形と GC の寸法を聞き、性質の名前と、名前の値を番号から引く。
pub(super) fn fonts(talk: &mut Talk<'_>) {
    create(talk, (1, 0, 0, 0, 10, 10, 0, 0));
    let request = talk.request(45, 0).u32(talk.id(2)).u16(5).u16(0).padded(b"fixed");
    talk.send(request);
    let request = talk.request(55, 0).u32(talk.id(3)).u32(talk.id(1)).u32(0);
    talk.send(request);
    for number in [2, 3, 1] {
        on(talk, 47, number);
    }
    talk.sync();
    let reply = talk.heard.iter().find(|packet| packet.len() > 60).cloned().unwrap();
    let count = usize::from(talk.order.u16(&reply[46..48]));
    for property in reply[60..].chunks(8).take(count) {
        let (name, value) = (talk.order.u32(property), talk.order.u32(&property[4..]));
        for atom in [name, value] {
            // 1 から 68 は数の値でもありうる。名前を引くのは、決まった名前より後の番号と、性質の名前。
            if atom == name || atom > 120 {
                let request = talk.request(17, 0).u32(atom);
                talk.send(request);
            }
        }
    }
}

pub(super) fn open(talk: &mut Talk<'_>, number: u32, name: &str) {
    let request = talk.request(45, 0).u32(talk.id(number)).u16(u16::try_from(name.len()).unwrap()).u16(0).padded(name.as_bytes());
    talk.send(request);
}

/// 名前の型で字形を開き、並べる。Xvfb の入れた字形によって答えが変わらない型だけを使う。
pub(super) fn names(talk: &mut Talk<'_>) {
    for (number, name) in [(1, "FIXED"), (2, "cur*"), (3, "f?xed"), (4, "-sake-no-such-*"), (5, "-misc-fixed-medium-r-semicondensed--13-120-75-75-c-60-iso8859-1")] {
        open(talk, number, name);
    }
    for (most, pattern) in [(10, "fixed"), (10, "6x13"), (10, "c?rsor"), (0, "fixed"), (10, "-sake-*")] {
        let request = talk.request(49, 0).u16(most).u16(u16::try_from(pattern.len()).unwrap()).padded(pattern.as_bytes());
        talk.send(request);
    }
}

pub(super) fn glyph_cursor(talk: &mut Talk<'_>, number: u32, (source, mask): (u32, u32), (shape, outline): (u16, u16)) {
    let source = talk.id(source);
    let mask = if mask == 0 { 0 } else { talk.id(mask) };
    let request = talk.request(94, 0).u32(talk.id(number)).u32(source).u32(mask).u16(shape).u16(outline);
    let request = [0, 0, 0, 0xFFFF, 0xFFFF, 0xFFFF].into_iter().fold(request, Request::u16);
    talk.send(request);
}

pub(super) fn cursors(talk: &mut Talk<'_>) {
    open(talk, 1, "cursor");
    // (番号, (形の字形, 型の字形), (形の字, 型の字))。同じ番号の二度目、無い字形、範囲の外の字を含む。
    for (number, fonts, characters) in [
        (2, (1, 1), (68, 69)),
        (2, (1, 1), (68, 69)),
        (3, (9, 1), (68, 69)),
        (3, (1, 9), (68, 69)),
        (3, (1, 1), (154, 69)),
        (3, (1, 1), (68, 154)),
        (3, (1, 0), (153, 9999)),
    ] {
        glyph_cursor(talk, number, fonts, characters);
    }
    for cursor in [talk.id(2), talk.id(9)] {
        let request = talk.request(1, 0).u32(talk.id(cursor & 1 | 4)).u32(talk.root).i16(0).i16(0).u16(5).u16(5).u16(0).u16(0).u32(0).u32(0x4000).u32(cursor);
        talk.send(request);
    }
    for number in [2, 2, 1] {
        on(talk, 95, number);
    }
    on(talk, 46, 1);
    on(talk, 46, 1);
}

#[test]
fn font_names_match_xvfb() {
    compare(Order::Little, names);
    compare(Order::Big, names);
}

#[test]
fn cursors_match_xvfb() {
    compare(Order::Little, cursors);
}

#[test]
fn fonts_match_xvfb() {
    compare(Order::Little, fonts);
    compare(Order::Big, fonts);
}
