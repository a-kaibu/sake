//! 台本で使う番号と、ウィンドウを作る補助。

use super::*;

pub(super) const EXPOSURE: u32 = 1 << 15;

pub(super) const STRUCTURE: u32 = 1 << 17;

pub(super) const SUBSTRUCTURE: u32 = 1 << 19;

pub(super) const VISIBILITY: u32 = 1 << 16;

pub(super) const PROPERTY: u32 = 1 << 22;

pub(super) const KEY: u32 = 1;

pub(super) const PRESS: u32 = 1 << 2;

pub(super) const RELEASE: u32 = 1 << 3;

/// (番号, 親の番号 (0 は根), x, y, 幅, 高さ, 縁, 選ぶ出来事)
pub(super) type Made = (u32, u32, i16, i16, u16, u16, u16, u32);

pub(super) fn create(talk: &mut Talk<'_>, (number, parent, x, y, width, height, border, events): Made) {
    let parent = if parent == 0 { talk.root } else { talk.id(parent) };
    let request = talk.request(1, 0).u32(talk.id(number)).u32(parent).i16(x).i16(y).u16(width).u16(height).u16(border).u16(0).u32(0).u32(0x800).u32(events);
    talk.send(request);
}

/// `windows` を作って、`mapped` の順に出す。
pub(super) fn opened(talk: &mut Talk<'_>, windows: &[Made], mapped: &[u32]) {
    for &window in windows {
        create(talk, window);
    }
    for &number in mapped {
        on(talk, 8, number);
    }
}

pub(super) fn on(talk: &mut Talk<'_>, opcode: u8, number: u32) {
    let request = talk.request(opcode, 0).u32(talk.id(number));
    talk.send(request);
}
