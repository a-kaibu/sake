//! 他の糸が間に入らない読み書きの演算。

use sake_save::Save;

/// 語と値から新しい語を作る演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) enum Atomic {
    /// 和 (32 ビットで折り返す)。
    #[save(1)]
    Add,
    /// ビットごとの積。
    #[save(2)]
    And,
    /// ビットごとの和。
    #[save(3)]
    Or,
    /// ビットごとの排他的な和。
    #[save(4)]
    Xor,
    /// 値に替える。
    #[save(5)]
    Exchange,
    /// 語が比べる値と同じなら値に替える。
    #[save(6)]
    CompareExchange,
    /// 符号のある大きい方。
    #[save(7)]
    Greatest,
    /// 符号のある小さい方。
    #[save(8)]
    Least,
    /// 符号の無い大きい方。
    #[save(9)]
    GreatestUnsigned,
    /// 符号の無い小さい方。
    #[save(10)]
    LeastUnsigned,
}

impl Atomic {
    /// 命令の番号の演算と、前の値を書くか。
    ///
    /// # 契約
    /// - 拒む: atomic の命令でなければ `None`
    /// - 後: 169 から 177 は前の値を書かず、180 から 189 は書く @test(atomics_change_the_word_the_way_their_names_say)
    pub(in crate::shading) const fn of(opcode: u32) -> Option<(Self, bool)> {
        Some(match opcode {
            169 => (Self::And, false),
            170 => (Self::Or, false),
            171 => (Self::Xor, false),
            172 => (Self::CompareExchange, false),
            173 => (Self::Add, false),
            174 => (Self::Greatest, false),
            175 => (Self::Least, false),
            176 => (Self::GreatestUnsigned, false),
            177 => (Self::LeastUnsigned, false),
            180 => (Self::Add, true),
            181 => (Self::And, true),
            182 => (Self::Or, true),
            183 => (Self::Xor, true),
            184 => (Self::Exchange, true),
            185 => (Self::CompareExchange, true),
            186 => (Self::Greatest, true),
            187 => (Self::Least, true),
            188 => (Self::GreatestUnsigned, true),
            189 => (Self::LeastUnsigned, true),
            _ => return None,
        })
    }

    /// 比べる値を引数に持つか。
    ///
    /// # 契約
    /// - 後: 比べて替える演算だけ真 @test(atomics_change_the_word_the_way_their_names_say)
    pub(in crate::shading) const fn compares(self) -> bool {
        matches!(self, Self::CompareExchange)
    }

    /// 語 `old` に値 `value` を当てた新しい語。`compare` は比べて替える演算の比べる値。
    ///
    /// # 契約
    /// - 後: 名前の演算の答え @test(atomics_change_the_word_the_way_their_names_say)
    pub(in crate::shading) fn apply(self, old: u32, compare: u32, value: u32) -> u32 {
        match self {
            Self::Add => old.wrapping_add(value),
            Self::And => old & value,
            Self::Or => old | value,
            Self::Xor => old ^ value,
            Self::Exchange => value,
            Self::CompareExchange => {
                if old == compare {
                    value
                } else {
                    old
                }
            }
            Self::Greatest => old.cast_signed().max(value.cast_signed()).cast_unsigned(),
            Self::Least => old.cast_signed().min(value.cast_signed()).cast_unsigned(),
            Self::GreatestUnsigned => old.max(value),
            Self::LeastUnsigned => old.min(value),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Atomic;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn atomics_change_the_word_the_way_their_names_say(old in any::<u32>(), compare in any::<u32>(), value in any::<u32>()) {
            let applied = [180, 181, 182, 183, 184, 185, 186, 187, 188, 189].map(|opcode| Atomic::of(opcode).unwrap().0.apply(old, compare, value));
            let (a, b) = (old.cast_signed(), value.cast_signed());
            let swapped = if old == compare { value } else { old };
            prop_assert_eq!(applied, [old.wrapping_add(value), old & value, old | value, old ^ value, value, swapped, a.max(b).cast_unsigned(), a.min(b).cast_unsigned(), old.max(value), old.min(value)]);
            prop_assert_eq!(Atomic::of(172), Some((Atomic::CompareExchange, false)));
            prop_assert!(Atomic::CompareExchange.compares() && !Atomic::Add.compares());
            prop_assert_eq!((Atomic::of(168), Atomic::of(178)), (None, None));
        }
    }
}
