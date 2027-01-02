//! TIFF の中身: バイトの順の名乗りと、位置で読む数。TIFF のファイルと、JPEG の Exif の塊が持つ。

use std::ops::Range;

use sake_num::Endian;

/// TIFF の中身と、その数のバイトの順。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tiff<'data> {
    /// 中身の全体。位置はその初めから数える。
    pub data: &'data [u8],
    /// 数のバイトの順。
    pub order: Endian,
}

impl<'data> Tiff<'data> {
    /// 初めの名乗り (`II` か `MM`) の順で読む中身。
    ///
    /// # 契約
    /// - 拒む: ほかの名乗り @test(tagged::tests::only_the_two_marks_open)
    /// - 後: `II` は下位が先、`MM` は上位が先 @test(tagged::tests::only_the_two_marks_open)
    #[must_use]
    pub fn opened(data: &'data [u8]) -> Option<Tiff<'data>> {
        let order = match data.first_chunk::<2>()? {
            b"II" => Endian::Little,
            b"MM" => Endian::Big,
            _ => return None,
        };
        Some(Tiff { data, order })
    }

    /// 位置 `place` のバイト。
    ///
    /// # 契約
    /// - 拒む: 中身に収まらない所 @test(tagged::tests::numbers_are_read_where_they_were_put)
    /// - 後: そのバイト @test(tagged::tests::numbers_are_read_where_they_were_put)
    #[must_use]
    pub fn bytes(self, place: Range<usize>) -> Option<&'data [u8]> {
        self.data.get(place)
    }

    /// 位置 `at` の 16 ビットの数。
    ///
    /// # 契約
    /// - 拒む: 中身に収まらない所 @test(tagged::tests::numbers_are_read_where_they_were_put)
    /// - 後: 名乗った順の数 @test(tagged::tests::numbers_are_read_where_they_were_put)
    #[must_use]
    pub fn short(self, at: usize) -> Option<u16> {
        Some(self.order.u16(*self.data.get(at..)?.first_chunk()?))
    }

    /// 位置 `at` の 32 ビットの数。
    ///
    /// # 契約
    /// - 拒む: 中身に収まらない所 @test(tagged::tests::numbers_are_read_where_they_were_put)
    /// - 後: 名乗った順の数 @test(tagged::tests::numbers_are_read_where_they_were_put)
    #[must_use]
    pub fn long(self, at: usize) -> Option<u32> {
        Some(self.order.u32(*self.data.get(at..)?.first_chunk()?))
    }

    /// 位置 `at` の 32 ビットの数を、位置か長さとして読む。
    ///
    /// # 契約
    /// - 拒む: 中身に収まらない所と、ホストの `usize` に収まらない数 @test(tagged::tests::numbers_are_read_where_they_were_put)
    /// - 後: [`Tiff::long`] の数 @test(tagged::tests::numbers_are_read_where_they_were_put)
    #[must_use]
    pub fn size(self, at: usize) -> Option<usize> {
        usize::try_from(self.long(at)?).ok()
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_num::Endian;

    use super::Tiff;

    proptest! {
        #[test]
        fn only_the_two_marks_open(mark in any::<[u8; 2]>()) {
            prop_assert_eq!(Tiff::opened(&mark).is_some(), &mark == b"II" || &mark == b"MM");
            prop_assert_eq!(Tiff::opened(b"II").map(|tiff| tiff.order), Some(Endian::Little));
            prop_assert_eq!(Tiff::opened(b"MM").map(|tiff| tiff.order), Some(Endian::Big));
            prop_assert_eq!(Tiff::opened(b"I"), None);
        }

        #[test]
        fn numbers_are_read_where_they_were_put(value in any::<u32>(), before in 0_usize..8, big in any::<bool>()) {
            let (mark, order) = if big { (b"MM", Endian::Big) } else { (b"II", Endian::Little) };
            let at = before.wrapping_add(2);
            let mut data = mark.to_vec();
            data.resize(at, 0);
            data.extend_from_slice(&order.arranged(value.to_le_bytes()));
            let tiff = Tiff::opened(&data).unwrap();
            prop_assert_eq!(tiff.long(at), Some(value));
            prop_assert_eq!(tiff.size(at), usize::try_from(value).ok());
            prop_assert_eq!(tiff.short(at), tiff.bytes(at..at.wrapping_add(2)).map(|bytes| order.u16([bytes[0], bytes[1]])));
            prop_assert_eq!(tiff.long(at.wrapping_add(1)), None);
            prop_assert_eq!(tiff.short(at.wrapping_add(3)), None);
            prop_assert_eq!(tiff.bytes(at..usize::MAX), None);
        }
    }
}
