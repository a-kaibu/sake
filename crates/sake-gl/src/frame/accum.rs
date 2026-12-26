//! 累積の面 (glAccum・glClearAccum、kikizake の opengl の accum-*、Windows 実機)。

use sake_num::{Absent, OrAbsent};
use crate::error::GlError;
use crate::format::Color;
use crate::frame::blend::byte;
use crate::frame::pen::writable;
use crate::frame::cells::largest;
use crate::frame::{Frame, planes, read_plane};
use crate::names::gl_enum;
use crate::number::truncated;
use crate::state::Groups;

gl_enum! {
    /// glAccum の演算。
    Operation {
        /// 色に数を掛けて累積へ足す。
        Accum = 0x100,
        /// 色に数を掛けて累積にする。
        Load = 0x101,
        /// 累積に数を掛けて色にする。
        Return = 0x102,
        /// 累積に数を掛ける。
        Mult = 0x103,
        /// 累積へ数を足す。
        Add = 0x104,
    }
}

/// 累積の一つの成分 (符号の付いた整数)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Channel {
    /// ビット数 (無い成分は 0)。
    pub(super) bits: u8,
}

impl Channel {
    /// 四つの成分のそれぞれに `change` を行った値。
    ///
    /// # 契約
    /// - 後: 成分ごとの答えを同じ順に並べたもの @test(clear_values_stop_below_the_largest)
    ///
    /// 篩型で絞らない: ビット数は形式の表が決める
    pub(super) fn each<T>(bits: [u8; 4], values: [T; 4], change: impl Fn(Channel, T) -> i16) -> [i16; 4] {
        let ([red_bits, green_bits, blue_bits, alpha_bits], [red, green, blue, alpha]) = (bits, values);
        let one = |bits: u8, value: T| change(Channel { bits }, value);
        [one(red_bits, red), one(green_bits, green), one(blue_bits, blue), one(alpha_bits, alpha)]
    }

    /// 最も大きい値。
    ///
    /// # 契約
    /// - 後: 2 の (ビット数 - 1) 乗より 1 小さい値。無い成分は 0 @test(channels_wrap_at_their_bits)
    fn most(self) -> f32 {
        f32::from(i16::MAX >> 16u8.saturating_sub(self.bits.max(1)))
    }

    /// 成分のビットに入れた整数。
    ///
    /// # 契約
    /// - 後: 端を越えると反対の端へ回る。無い成分は 0 @test(channels_wrap_at_their_bits)
    ///
    /// 篩型で絞らない: どの整数でも (回す)
    pub(super) fn wrapped(self, value: i32) -> i16 {
        let unused = 32u32.saturating_sub(u32::from(self.bits));
        let [low, high, ..] = (value.unbounded_shl(unused) >> unused.min(31)).to_le_bytes();
        i16::from_le_bytes([low, high])
    }

    /// 消す値 `value` (-1 から 1) の整数。
    ///
    /// # 契約
    /// - 後: 最も大きい値を掛けて切り捨て、最も大きい値より 1 小さい値までにした整数 @test(clear_values_stop_below_the_largest)
    ///
    /// 篩型で絞らない: 値はビットに回して収める
    pub(super) fn cleared(self, value: f32) -> i16 {
        self.wrapped(truncated((value * self.most()).trunc().min(self.most() - 1.0)))
    }

    /// 面の成分 `color` (最も大きい値は `most`) に数を掛けた、累積の単位の値。
    ///
    /// # 契約
    /// - 後: 二つの最も大きい値の比を成分に掛けてから `scale` を掛け、切り捨てた整数。無い成分は 1.0 と同じ @test(operations_step_as_measured)
    ///
    /// 篩型で絞らない: 成分は形式のビット数に収まる値だけを渡す
    fn scaled(self, color: Option<u8>, most: u8, scale: f32) -> i32 {
        truncated(color.map(|color| scale * (f32::from(color) * (self.most() / f32::from(most)))).absent(Absent::NotFound, scale * self.most()))
    }
}

impl Frame {
    /// 累積の演算 `word` を、数 `value` で行う (glAccum)。
    ///
    /// # 契約
    /// - 拒む: 知らない演算は [`GlError::InvalidEnum`]、累積の無い形式は [`GlError::InvalidOperation`]
    /// - 後: はさみの内側の画素の、累積か、書いてよい色の成分だけが変わる @test(operations_step_as_measured)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(operations_step_as_measured)
    ///
    /// 篩型で絞らない: ゲストの渡すどの語と数でも
    #[flux_rs::spec(fn(&mut Self, &Groups, u32, f32) -> Result<(), GlError>)]
    pub fn accumulate(&mut self, groups: &Groups, word: u32, value: f32) -> Result<(), GlError> {
        let operation = Operation::new(word).ok_or(GlError::InvalidEnum)?;
        let (total, bits) = self.format.accum();
        if total == 0 {
            return Err(GlError::InvalidOperation);
        }
        let bounds = writable(self, groups);
        for y in bounds.bottom..bounds.top {
            for at in self.row(y, bounds.left, bounds.right) {
                match operation {
                    Operation::Return => self.give_back(groups, at, bits, value),
                    Operation::Accum | Operation::Load | Operation::Mult | Operation::Add => self.gather(groups, at, bits, operation, value),
                }
            }
        }
        Ok(())
    }

    /// 画素 `at` の累積を変える。
    ///
    /// # 契約
    /// - 後: 演算ごとの式の値。端を越えると回る @test(operations_step_as_measured)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号は [`Frame::row`] の返したもの
    #[flux_rs::spec(fn(&mut Self, &Groups, usize, [u8; 4], Operation, f32))]
    fn gather(&mut self, groups: &Groups, at: usize, bits: [u8; 4], operation: Operation, value: f32) {
        let channels = self.channels();
        let Some([red, green, blue]) = self.pixels(read_plane(groups.read)).get(at).map(|raw| channels.unpack(*raw)) else { return };
        let [red_most, green_most, blue_most] = channels.bits().map(largest);
        let colors = [(Some(red), red_most), (Some(green), green_most), (Some(blue), blue_most), (self.alpha_at(at), u8::MAX)];
        let Some(held) = self.accum.get_mut(at) else { return };
        let [held_red, held_green, held_blue, held_alpha] = *held;
        let [red, green, blue, alpha] = colors;
        let step = |channel: Channel, (held, (color, most)): (i16, (Option<u8>, u8))| {
            let old = i32::from(held);
            channel.wrapped(match operation {
                Operation::Load => channel.scaled(color, most, value),
                Operation::Accum => old.wrapping_add(channel.scaled(color, most, value)),
                Operation::Mult => truncated(f32::from(held) * value),
                Operation::Add => old.wrapping_add(truncated(value * channel.most() + 0.5)),
                Operation::Return => old,
            })
        };
        *held = Channel::each(bits, [(held_red, red), (held_green, green), (held_blue, blue), (held_alpha, alpha)], step);
    }

    /// 画素 `at` の累積に数を掛けて色へ戻す。
    ///
    /// # 契約
    /// - 後: 書く色の面の、書いてよい成分だけが、16 ビット以下の面では四捨五入、他は切り捨てた値になる @test(operations_step_as_measured)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号は [`Frame::row`] の返したもの
    #[flux_rs::spec(fn(&mut Self, &Groups, usize, [u8; 4], f32))]
    fn give_back(&mut self, groups: &Groups, at: usize, bits: [u8; 4], value: f32) {
        let channels = self.channels();
        let half = if matches!(self.format.color, Color::Bits32 | Color::Bits24) { 0.0 } else { 0.5 };
        let Some([red, green, blue, alpha]) = self.accum.get(at).copied() else { return };
        let ([red_bits, green_bits, blue_bits, alpha_bits], [red_most, green_most, blue_most]) = (bits, channels.bits().map(largest));
        let one = |held: i16, bits: u8, most: u8| byte((f32::from(held) * (value / Channel { bits }.most()) * f32::from(most) + half).min(f32::from(most)));
        let new = [one(red, red_bits, red_most), one(green, green_bits, green_most), one(blue, blue_bits, blue_most)];
        let [red_mask, green_mask, blue_mask, alpha_mask] = groups.color.mask;
        for plane in planes(self.format, groups.color.draw) {
            if let Some(raw) = self.pixels_mut(*plane).get_mut(at) {
                let mut kept = channels.unpack(*raw);
                for ((held, new), mask) in kept.iter_mut().zip(new).zip([red_mask, green_mask, blue_mask]) {
                    if mask != 0 {
                        *held = new;
                    }
                }
                *raw = channels.pack(kept);
            }
        }
        if alpha_mask != 0 && !planes(self.format, groups.color.draw).is_empty() && let Some(held) = self.alpha.get_mut(at) {
            *held = one(alpha, alpha_bits, u8::MAX);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::frame::Dims;
    use super::{Channel, Operation};
    use crate::error::GlError;
    use crate::format::Number;
    use crate::frame::{Frame, Plane};
    use crate::state::Groups;

    #[test]
    fn channels_wrap_at_their_bits() {
        assert_eq!([(16, 32768), (16, -32769), (5, 16), (0, 7)].map(|(bits, value)| Channel { bits }.wrapped(value)), [-32768, 32767, -16, 0]);
        assert_eq!([16, 11, 5, 0].map(|bits| Channel { bits }.most()), [32767.0, 1023.0, 15.0, 0.0]);
    }

    #[test]
    fn clear_values_stop_below_the_largest() {
        assert_eq!(Channel::each([16, 11, 8, 0], [1.0, -1.0, 0.5, 1.0], Channel::cleared), [32766, -1023, 63, 0]);
    }

    #[test]
    fn operations_step_as_measured() {
        let format = Number::new(5).unwrap().format();
        let (mut frame, groups) = (Frame::new(format, Dims { width: 1, height: 1 }), Groups::new(format, Dims { width: 1, height: 1 }));
        frame.front.fill(0x0080_40ff);
        assert_eq!(frame.accumulate(&groups, 0x105, 1.0), Err(GlError::InvalidEnum));
        let mut held = Vec::new();
        for (operation, value) in [(Operation::Load, 0.5), (Operation::Accum, 0.5), (Operation::Mult, 0.5), (Operation::Add, 0.25)] {
            frame.accumulate(&groups, operation.word(), value).unwrap();
            held.push(frame.accum.first().copied().unwrap());
        }
        assert_eq!(held, [[8223, 4111, 16383, 0], [16446, 8222, 32766, 0], [8223, 4111, 16383, 0], [16415, 12303, 24575, 8192]]);
        frame.accumulate(&groups, Operation::Return.word(), 1.0).unwrap();
        assert_eq!((frame.line(Plane::Front, 0), frame.alpha_at(0)), (&[0x007f_5fbf][..], Some(63)));
        let index = Number::new(9).unwrap().format();
        assert_eq!(Frame::new(index, Dims { width: 1, height: 1 }).accumulate(&groups, 0x101, 1.0), Err(GlError::InvalidOperation));
        assert_eq!(Operation::ALL.len(), 5);
    }
}

#[cfg(test)]
/// 乱数の入力で性質を確かめる。
mod random {
    use crate::frame::Dims;
    use proptest::prelude::*;

    use crate::error::GlError;
    use crate::format::Number;
    use crate::frame::{Frame, Plane};
    use crate::state::Groups;

    proptest! {
        /// 0 を読み込んで戻すと、描く面は黒になる。
        #[test]
        fn returning_nothing_paints_black(pixel in any::<u32>(), word in any::<u32>()) {
            let format = Number::new(1).unwrap().format();
            let mut frame = Frame::new(format, Dims { width: 4, height: 4 });
            let groups = Groups::new(format, Dims { width: 4, height: 4 });
            for plane in [Plane::Front, Plane::Back] {
                frame.pixels_mut(plane).fill(pixel);
            }
            if !(0x100..=0x104).contains(&word) {
                prop_assert_eq!(frame.accumulate(&groups, word, 1.0), Err(GlError::InvalidEnum));
            }
            frame.accumulate(&groups, 0x101, 0.0).unwrap();
            frame.accumulate(&groups, 0x102, 1.0).unwrap();
            let black = |plane| frame.pixels(plane).iter().all(|raw| raw.trailing_zeros() >= 24);
            prop_assert!(black(Plane::Front) || black(Plane::Back));
        }
    }
}
