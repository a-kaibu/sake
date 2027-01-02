//! 面を消す (glClear、kikizake の opengl の clear-*、Windows 実機)。

use sake_num::{Absent, OrAbsent};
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
    pub fn clear(&mut self, groups: &Groups, buffers: Buffers) {
        let bounds = writable(self, groups);
        for y in bounds.bottom..bounds.top {
            let row = self.row(y, bounds.left, bounds.right);
            if buffers.color {
                self.clear_color(groups, y, Span { left: bounds.left, right: bounds.right, shared: self.shares_columns(groups) }, &row);
            }
            if buffers.depth && groups.depth.write != 0 {
                let value = u64::from(cleared_depth(groups.depth.clear, self.format.depth));
                self.depth.get_mut(row.clone()).absent(Absent::PastEnd, &mut []).fill(value);
            }
            if buffers.stencil {
                let (value, mask) = (groups.stencil.clear, groups.stencil.write);
                self.stencil.get_mut(row.clone()).absent(Absent::PastEnd, &mut []).iter_mut().for_each(|held| *held = *held & !mask | value & mask);
            }
            if buffers.accum {
                let (_, bits) = self.format.accum();
                let value = Channel::each(bits, groups.clear_accum, Channel::cleared);
                self.accum.get_mut(row).absent(Absent::PastEnd, &mut []).fill(value);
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
            // ディザが無く全ての成分を書くなら、どの画素も同じ値になる。
            if !clearing.dithered && [red, green, blue] == [u8::MAX; 3] {
                pixels.fill(channels.pack(clearing.colors(None, down)));
                continue;
            }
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
    /// ドライバーのある機械の 8 ビットの面か。成分は単精度の積の最も近い整数にする。
    exact: bool,
}

impl Clearing {
    /// 形式 `format`、成分の置き方 `channels` の面を、状態 `groups` で消す変え方。
    ///
    /// # 契約
    /// - 後: 8 ビットより少ない成分の面だけがディザを受ける @test(dithered_clears_vary_by_pixel)
    fn new(groups: &Groups, format: Format, channels: Channels) -> Clearing {
        let bits = channels.bits();
        let dithered = groups.enables.has(Cap::Dither) && bits.iter().any(|bits| *bits < 8);
        let exact = groups.exact && bits == [8; 3];
        Clearing { color: groups.color.clear, bits, dithered, half: if format.color == Color::Bits24 { 0.0 } else { 0.5 }, exact }
    }

    /// ディザの表の列 `column` (無ければ半分を足す)、面の上から `down` 番目の行の画素の赤・緑・青。
    ///
    /// # 契約
    /// - 後: 最も大きい値を掛け、ディザの値か半分を足して切り捨てた成分 @test(dithered_clears_vary_by_pixel)
    fn colors(&self, column: Option<u32>, down: u32) -> [u8; 3] {
        let ([red, green, blue, _], [red_bits, green_bits, blue_bits]) = (self.color, self.bits);
        let add = if self.dithered { column.map(|x| dither(x, down)).absent(Absent::Omitted, 0.5) } else { self.half };
        let one = |value: f32, bits: u8| {
            let scaled = value * f32::from(largest(bits));
            byte(if self.exact { scaled.round_ties_even() } else { scaled + add })
        };
        [one(red, red_bits), one(green, green_bits), one(blue, blue_bits)]
    }

    /// ディザの表の列 `column` (無ければ半分を足す)、面の上から `down` 番目の行の画素の、消す番号 `index` の整数の番号。
    ///
    /// # 契約
    /// - 後: ディザの値か半分を足して切り捨てた番号 @test(uneven_indexes_are_dithered)
    fn index(&self, index: f32, column: Option<u32>, down: u32) -> u32 {
        index_word(f64::from(index + column.filter(|_| self.dithered).map(|x| dither(x, down)).absent(Absent::Omitted, 0.5)))
    }

    /// アルファ。
    ///
    /// # 契約
    /// - 後: 255 倍して切り捨てた値。どの形式でもディザを受けない @test(clears_respect_the_masks) @test(dithered_clears_vary_by_pixel)
    fn alpha(&self) -> u8 {
        let [_, _, _, alpha] = self.color;
        byte(if self.exact { (alpha * 255.0).round_ties_even() } else { alpha * 255.0 })
    }
}

#[cfg(test)]
mod tests;
