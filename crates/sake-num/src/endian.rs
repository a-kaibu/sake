//! 数のバイトの並ぶ順。

/// 二つ以上のバイトで表す数の、バイトの並ぶ順。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endian {
    /// 下位が先。
    Little,
    /// 上位が先。
    Big,
}

impl Endian {
    /// この順で並ぶ 16 ビットの数。
    ///
    /// # 契約
    /// - 後: [`Endian::arranged`] で下位を先にしたバイトの数と同じ @test(endian::tests::numbers_come_back_from_either_order)
    #[must_use]
    pub const fn u16(self, bytes: [u8; 2]) -> u16 {
        match self {
            Endian::Little => u16::from_le_bytes(bytes),
            Endian::Big => u16::from_be_bytes(bytes),
        }
    }

    /// この順で並ぶ 32 ビットの数。
    ///
    /// # 契約
    /// - 後: [`Endian::arranged`] で下位を先にしたバイトの数と同じ @test(endian::tests::numbers_come_back_from_either_order)
    #[must_use]
    pub const fn u32(self, bytes: [u8; 4]) -> u32 {
        match self {
            Endian::Little => u32::from_le_bytes(bytes),
            Endian::Big => u32::from_be_bytes(bytes),
        }
    }

    /// 下位が先の一つの数のバイトを、この順にする。同じ操作で元に戻る。
    ///
    /// # 契約
    /// - 後: [`Endian::Big`] なら逆の順、[`Endian::Little`] ならそのまま @test(endian::tests::numbers_come_back_from_either_order)
    #[must_use]
    pub fn arranged<const N: usize>(self, mut number: [u8; N]) -> [u8; N] {
        self.turn(&mut number);
        number
    }

    /// 下位が先の一つの数のバイト `number` を、その場でこの順にする。同じ操作で元に戻る。
    ///
    /// # 契約
    /// - 後: [`Endian::Big`] なら逆の順、[`Endian::Little`] ならそのまま @test(endian::tests::turning_twice_gives_the_number_back)
    pub fn turn(self, number: &mut [u8]) {
        if self == Endian::Big {
            number.reverse();
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::Endian;

    proptest! {
        #[test]
        fn numbers_come_back_from_either_order(half in any::<u16>(), word in any::<u32>()) {
            prop_assert_eq!(Endian::Big.arranged(word.to_le_bytes()), word.to_be_bytes());
            prop_assert_eq!(Endian::Little.arranged(word.to_le_bytes()), word.to_le_bytes());
            for order in [Endian::Little, Endian::Big] {
                prop_assert_eq!(order.u16(order.arranged(half.to_le_bytes())), half);
                prop_assert_eq!(order.u32(order.arranged(word.to_le_bytes())), word);
            }
        }

        #[test]
        fn turning_twice_gives_the_number_back(number in proptest::collection::vec(any::<u8>(), 0..9)) {
            for order in [Endian::Little, Endian::Big] {
                let mut turned = number.clone();
                order.turn(&mut turned);
                prop_assert_eq!(turned.iter().eq(number.iter().rev()), order == Endian::Big || number.iter().eq(number.iter().rev()));
                order.turn(&mut turned);
                prop_assert_eq!(&turned, &number);
            }
        }
    }
}
