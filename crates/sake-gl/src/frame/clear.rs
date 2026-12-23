//! 面を消す (glClear、kikizake の opengl の clear-*、Windows 実機)。

use crate::enable::Cap;
use crate::error::GlError;
use crate::format::{Color, Format};
use crate::frame::accum::Channel;
use crate::frame::blend::{byte, dither};
use crate::frame::pen::writable;
use crate::frame::cells::{Channels, largest};
use crate::frame::{Frame, cleared_depth, indexed, planes};
use crate::number::index_word;
use crate::state::Groups;

/// 消す面の組 (glClear の引数)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buffers {
    /// 色。
    pub color: bool,
    /// 奥行き。
    pub depth: bool,
    /// ステンシル。
    pub stencil: bool,
    /// 累積。
    pub accum: bool,
}

/// GL_DEPTH_BUFFER_BIT。
const DEPTH: u32 = 0x100;
/// GL_ACCUM_BUFFER_BIT。
const ACCUM: u32 = 0x200;
/// GL_STENCIL_BUFFER_BIT。
const STENCIL: u32 = 0x400;
/// GL_COLOR_BUFFER_BIT。
const COLOR: u32 = 0x4000;

impl Buffers {
    /// ビット `bits` の組。
    ///
    /// # 契約
    /// - 拒む: 四つの他のビットがあれば [`GlError::InvalidValue`] @test(unknown_bits_are_refused)
    /// - 後: ビットの立った面 @test(unknown_bits_are_refused)
    ///
    /// 篩型で絞らない: ゲストの渡すどの語でも (知らないビットは拒む)
    #[flux_rs::spec(fn(u32) -> Result<Buffers, GlError>)]
    pub const fn new(bits: u32) -> Result<Buffers, GlError> {
        if bits & !(DEPTH | ACCUM | STENCIL | COLOR) != 0 {
            return Err(GlError::InvalidValue);
        }
        Ok(Buffers { color: bits & COLOR != 0, depth: bits & DEPTH != 0, stencil: bits & STENCIL != 0, accum: bits & ACCUM != 0 })
    }
}

impl Frame {
    /// 面 `buffers` を、状態 `groups` の消す値にする。
    ///
    /// # 契約
    /// - 後: はさみの内側の、書いてよいビットだけが消す値になる @test(clears_respect_the_masks) @test(dithered_clears_vary_by_pixel)
    /// - 変える: self
    pub fn clear(&mut self, groups: &Groups, buffers: Buffers) {
        let bounds = writable(self, groups);
        for y in bounds.bottom..bounds.top {
            let row = self.row(y, bounds.left, bounds.right);
            if buffers.color {
                self.clear_color(groups, y, Span { left: bounds.left, right: bounds.right, shared: self.shares_columns(groups) }, &row);
            }
            if buffers.depth && groups.depth.write != 0 {
                let value = u64::from(cleared_depth(groups.depth.clear, self.format.depth));
                self.depth.get_mut(row.clone()).unwrap_or(&mut []).fill(value);
            }
            if buffers.stencil {
                let (value, mask) = (groups.stencil.clear, groups.stencil.write);
                self.stencil.get_mut(row.clone()).unwrap_or(&mut []).iter_mut().for_each(|held| *held = *held & !mask | value & mask);
            }
            if buffers.accum {
                let (_, bits) = self.format.accum();
                let value = Channel::each(bits, groups.clear_accum, Channel::cleared);
                self.accum.get_mut(row).unwrap_or(&mut []).fill(value);
            }
        }
    }

    /// 状態 `groups` で色を消すとき、ディザの表の列がバイトごとに進むか。
    ///
    /// # 契約
    /// - 後: 4 ビットの面で、番号のビットか、赤・緑・青の成分の一部を残すとき @test(partial_clears_of_halves_share_columns)
    fn shares_columns(&self, groups: &Groups) -> bool {
        let [red, green, blue, _] = groups.color.mask;
        let whole = if indexed(self.format) { groups.color.index_mask & self.format.index_mask() == self.format.index_mask() } else { ![red, green, blue].contains(&0) };
        self.format.color == Color::Bits4 && !whole
    }

    /// 行 `y` の列 `span` の画素 `row` の色を消す。
    ///
    /// # 契約
    /// - 後: 書く色の面の、書いてよい成分だけが消す色になる @test(clears_respect_the_masks) @test(dithered_clears_vary_by_pixel)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 行は [`Frame::row`] の返したもの
    #[flux_rs::spec(fn(&mut Self, &Groups, u32, Span, &core::ops::Range<usize>))]
    fn clear_color(&mut self, groups: &Groups, y: u32, span: Span, row: &core::ops::Range<usize>) {
        let (format, state, down) = (self.format, &groups.color, self.down(y));
        let clearing = Clearing::new(groups, format, self.channels());
        for plane in planes(format, state.draw) {
            if indexed(format) {
                let mask = state.index_mask & format.index_mask();
                let uneven = clearing.dithered && state.clear_index.fract() != 0.0 && mask == format.index_mask();
                for (at, x) in row.clone().zip(span.left..) {
                    let value = clearing.index(state.clear_index, span.column(x), down) & format.index_mask();
                    if uneven { self.write_uneven_at(*plane, at, value) } else { self.write_index_at(*plane, at, value, mask) }
                }
                continue;
            }
            let channels = self.channels();
            let Some(pixels) = self.pixels_mut(*plane).get_mut(row.clone()) else { continue };
            let [red, green, blue, _] = state.mask.map(|mask| if mask != 0 { u8::MAX } else { 0 });
            for (held, x) in pixels.iter_mut().zip(span.left..) {
                let ([old_red, old_green, old_blue], [new_red, new_green, new_blue]) = (channels.unpack(*held), clearing.colors(span.column(x), down));
                *held = channels.pack([old_red & !red | new_red & red, old_green & !green | new_green & green, old_blue & !blue | new_blue & blue]);
            }
        }
        let [_, _, _, mask] = state.mask;
        if mask != 0 && !planes(format, state.draw).is_empty() && let Some(pixels) = self.alpha.get_mut(row.clone()) {
            pixels.fill(clearing.alpha());
        }
    }
}

/// 消す行の、列の範囲。
#[derive(Clone, Copy, Debug)]
pub(super) struct Span {
    /// 始めの列。
    pub(super) left: u32,
    /// 終わりの列の次。
    pub(super) right: u32,
    /// 二つの画素の入る 1 バイトごとに、ディザの表の列が 1 つ進むか (4 ビットの面で、番号か色の一部だけを消すとき)。
    pub(super) shared: bool,
}

impl Span {
    /// 列 `x` の画素が使うディザの表の列。
    ///
    /// バイトごとに進むときは、右の画素はそのバイトの列、左の画素は前のバイトの列を使い、範囲の終わりの
    /// 左だけの画素はそのバイトの列を使う (guest/gldither.golden の exact)。
    ///
    /// # 契約
    /// - 拒む: バイトごとに進む範囲の始めの、左の画素は、表を使わないので `None`
    /// - 後: 表の列 @test(halves_share_the_column_of_the_byte_before) @kani(gl_dither_halves)
    ///
    /// 篩型で絞らない: 列は範囲の中のもの
    #[flux_rs::spec(fn(Self, u32) -> Option<u32>)]
    pub(super) const fn column(self, x: u32) -> Option<u32> {
        if !self.shared {
            return Some(x);
        }
        let column = self.left.saturating_add((x / 2).saturating_sub(self.left / 2));
        if x % 2 == 1 || x.saturating_add(1) == self.right {
            Some(column)
        } else if x == self.left {
            None
        } else {
            Some(column.saturating_sub(1))
        }
    }
}

/// 消す色の、面の成分への変え方。
#[derive(Clone, Copy, Debug)]
struct Clearing {
    /// 消す色 (0 から 1)。
    color: [f32; 4],
    /// 赤・緑・青のビット数。
    bits: [u8; 3],
    /// ディザを掛けるか。
    dithered: bool,
    /// 足す値 (ディザを掛けないとき)。24 ビットの面だけは切り捨てる。
    half: f32,
}

impl Clearing {
    /// 形式 `format`、成分の置き方 `channels` の面を、状態 `groups` で消す変え方。
    ///
    /// # 契約
    /// - 後: 8 ビットより少ない成分の面だけがディザを受ける @test(dithered_clears_vary_by_pixel)
    fn new(groups: &Groups, format: Format, channels: Channels) -> Clearing {
        let bits = channels.bits();
        let dithered = groups.enables.has(Cap::Dither) && bits.iter().any(|bits| *bits < 8);
        Clearing { color: groups.color.clear, bits, dithered, half: if format.color == Color::Bits24 { 0.0 } else { 0.5 } }
    }

    /// ディザの表の列 `column` (無ければ半分を足す)、面の上から `down` 番目の行の画素の赤・緑・青。
    ///
    /// # 契約
    /// - 後: 最も大きい値を掛け、ディザの値か半分を足して切り捨てた成分 @test(dithered_clears_vary_by_pixel)
    ///
    /// 篩型で絞らない: どの画素でも
    #[flux_rs::spec(fn(&Self, Option<u32>, u32) -> [u8; 3])]
    fn colors(&self, column: Option<u32>, down: u32) -> [u8; 3] {
        let ([red, green, blue, _], [red_bits, green_bits, blue_bits]) = (self.color, self.bits);
        let add = if self.dithered { column.map_or(0.5, |x| dither(x, down)) } else { self.half };
        let one = |value: f32, bits: u8| byte(value * f32::from(largest(bits)) + add);
        [one(red, red_bits), one(green, green_bits), one(blue, blue_bits)]
    }

    /// ディザの表の列 `column` (無ければ半分を足す)、面の上から `down` 番目の行の画素の、消す番号 `index` の整数の番号。
    ///
    /// # 契約
    /// - 後: ディザの値か半分を足して切り捨てた番号 @test(uneven_indexes_are_dithered)
    ///
    /// 篩型で絞らない: どの画素でも
    #[flux_rs::spec(fn(&Self, f32, Option<u32>, u32) -> u32)]
    fn index(&self, index: f32, column: Option<u32>, down: u32) -> u32 {
        index_word(f64::from(index + column.filter(|_| self.dithered).map_or(0.5, |x| dither(x, down))))
    }

    /// アルファ。
    ///
    /// # 契約
    /// - 後: 255 倍して切り捨てた値。どの形式でもディザを受けない @test(clears_respect_the_masks) @test(dithered_clears_vary_by_pixel)
    ///
    /// 篩型で絞らない: 8 ビットのどの値でも
    #[flux_rs::spec(fn(&Self) -> u8)]
    fn alpha(&self) -> u8 {
        let [_, _, _, alpha] = self.color;
        byte(alpha * 255.0)
    }
}

#[cfg(test)]
mod tests {
    use super::{Buffers, COLOR, Span};
    use crate::enable::Cap;
    use crate::error::GlError;
    use crate::format::Number;
    use crate::frame::cells::Cells;
    use crate::frame::{Frame, Plane};
    use crate::state::{Area, Groups};

    fn start(number: u32) -> (Frame, Groups) {
        let format = Number::new(number).unwrap().format();
        (Frame::new(format, 4, 2), Groups::new(format, 4, 2))
    }

    #[test]
    fn unknown_bits_are_refused() {
        assert_eq!(Buffers::new(0x4001), Err(GlError::InvalidValue));
        assert_eq!(Buffers::new(0x4700), Ok(Buffers { color: true, depth: true, stencil: true, accum: true }));
        assert_eq!(Buffers::new(0x100), Ok(Buffers { color: false, depth: true, stencil: false, accum: false }));
    }

    #[test]
    fn clears_respect_the_masks() {
        let (mut frame, mut groups) = start(5);
        groups.color.clear = [1.0, 0.5, 0.0, 0.5];
        groups.color.mask = [1, 1, 0, 1];
        groups.stencil.clear = 0xff;
        groups.stencil.write = 0x0f;
        groups.enables.switch(Cap::ScissorTest, true);
        groups.scissor = Area { x: 1, y: 0, width: 2, height: 1 };
        frame.front.fill(0x0000_0001);
        frame.clear(&groups, Buffers::new(0x4700).unwrap());
        assert_eq!(frame.line(Plane::Front, 0), [1, 0x00ff_8001, 0x00ff_8001, 1]);
        assert_eq!((frame.alpha.get(1), frame.stencil_at(1), frame.depth_at(1), frame.depth_at(0)), (Some(&127), 0x0f, 0xffff_fffe, 0));
        groups.depth.write = 0;
        groups.depth.clear = 0.0;
        frame.clear(&groups, Buffers::new(0x100).unwrap());
        assert_eq!(frame.depth_at(1), 0xffff_fffe);
        let (mut index, mut groups) = start(29);
        groups.color.clear_index = 77.0;
        groups.color.index_mask = 0xf0;
        index.front.fill(3);
        index.clear(&groups, Buffers::new(COLOR).unwrap());
        assert_eq!(index.line(Plane::Front, 1), [0x43; 4]);
    }

    #[test]
    fn halves_share_the_column_of_the_byte_before() {
        let columns = |left, right| (left..right).map(|x| Span { left, right, shared: true }.column(x)).collect::<Vec<_>>();
        assert_eq!(columns(0, 9), [None, Some(0), Some(0), Some(1), Some(1), Some(2), Some(2), Some(3), Some(4)]);
        assert_eq!(columns(1, 7), [1, 1, 2, 2, 3, 4].map(Some));
        assert_eq!(columns(3, 6), [3, 3, 4].map(Some));
    }

    #[test]
    fn partial_clears_of_halves_share_columns() {
        let clear = |number: u32, mask: u8| {
            let (mut frame, mut groups) = start(number);
            (groups.color.clear_index, groups.color.index_mask) = (0.5, u32::from(mask));
            (groups.color.clear, groups.color.mask) = ([0.0, 0.0, 0.5, 0.0], [mask & 2, 1, 1, 1]);
            frame.clear(&groups, Buffers::new(COLOR).unwrap());
            frame.line(Plane::Front, 0).to_vec()
        };
        assert_eq!([clear(35, 1), clear(35, 0xf), clear(31, 1), clear(31, 2)], [[1, 1, 1, 0], [1, 0, 1, 0], [12, 12, 12, 0], [12, 0, 12, 0]].map(Vec::from));
    }

    #[test]
    fn uneven_indexes_are_dithered() {
        let clear = |number: u32, index: f32, mask: u32, dithered: bool| {
            let (mut frame, mut groups) = start(number);
            frame.dress(Cells::new(frame.format(), false, &[[0; 3], [0x80, 0, 0], [0, 0x80, 0], [0x80, 0x80, 0]]));
            (groups.color.clear_index, groups.color.index_mask) = (index, mask);
            groups.enables.switch(Cap::Dither, dithered);
            frame.clear(&groups, Buffers::new(COLOR).unwrap());
            [0, 1].map(|y| frame.line(Plane::Front, y).to_vec())
        };
        assert_eq!([clear(29, 2.25, 0xff, true), clear(29, 2.25, 0xff, false), clear(29, 255.75, 0xff, false)], [[vec![3, 2, 3, 2], vec![2; 4]], [vec![2; 4], vec![2; 4]], [vec![0; 4], vec![0; 4]]]);
        // 32 ビットの面はディザを受けず、16 ビットの面には一つ前の番号の色の上の 8 ビットが入る。
        assert_eq!([clear(9, 2.5, 0xff, true), clear(23, 2.25, 0xff, true)], [[vec![0x0080_8000; 4], vec![0x0080_8000; 4]], [vec![1, 0x3c, 1, 0x3c], vec![0x3c; 4]]]);
        assert_eq!([clear(23, 2.0, 0xff, true), clear(23, 2.25, 3, true)], [[vec![0x1e0; 4], vec![0x1e0; 4]], [vec![0x3de0, 0x1e0, 0x3de0, 0x1e0], vec![0x1e0; 4]]]);
    }

    #[test]
    fn dithered_clears_vary_by_pixel() {
        let (mut frame, mut groups) = start(19);
        groups.color.clear = [0.5; 4];
        frame.clear(&groups, Buffers::new(COLOR).unwrap());
        // 15.5 に (15.5・7.5・13.5・5.5) / 16 を足して切り捨てる。
        assert_eq!(frame.line(Plane::Front, 0), [0x4210, 0x3def, 0x4210, 0x3def]);
        groups.enables.switch(Cap::Dither, false);
        frame.clear(&groups, Buffers::new(COLOR).unwrap());
        assert_eq!(frame.line(Plane::Front, 0), [0x4210; 4]);
        let (mut frame, mut groups) = start(21);
        groups.color.clear = [0.3; 4];
        frame.clear(&groups, Buffers::new(COLOR).unwrap());
        assert_eq!(frame.alpha, [0x4c; 8]);
    }
}
