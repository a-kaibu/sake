//! 表の要素の型と、その読み替え。

use super::*;

/// ゲストの渡す表の値の型 (単精度・32 ビット・16 ビット)。
pub trait Entry: Component {
    /// 一つの値のバイトの数。
    const SIZE: u32;

    /// 並んだバイトの値。
    ///
    /// # 契約
    /// - 後: 小さい端の順の値の並び @test(entries_come_back_as_measured)
    fn list(bytes: &[u8]) -> Vec<Self>;

    /// 並んだバイトの表。
    ///
    /// # 契約
    /// - 後: [`Entry::list`] の値の表 @test(tables_are_read_back)
    fn table(bytes: &[u8]) -> Table;

    /// 値のバイトを `out` の後ろに足す。
    ///
    /// # 契約
    /// - 後: 小さい端の順のバイトが足される @test(entries_come_back_as_measured)
    #[flux_rs::spec(fn(Self, &mut Vec<u8>))]
    fn put(self, out: &mut Vec<u8>);

    /// 番号の表の値。
    ///
    /// # 契約
    /// - 後: 整数は同じビット、小数は四捨五入 @test(entries_come_back_as_measured)
    fn to_index(self) -> i32;

    /// 成分の表の値。
    ///
    /// # 契約
    /// - 後: 整数は倍率を掛けた値 (32 ビットの最も大きい値は 1 を少し超える)、小数は 0 から 1 に止めた値 @test(entries_come_back_as_measured)
    fn to_level(self) -> f32 {
        self.color()
    }

    /// 番号 `value` を読み出した値。
    ///
    /// # 契約
    /// - 後: 整数は下のビット、小数は最も近い値 @test(entries_come_back_as_measured)
    fn of_index(value: i32) -> Self;

    /// 成分 `value` を読み出した値。
    ///
    /// # 契約
    /// - 後: 倍率を掛けて四捨五入した整数か、同じ小数 @test(entries_come_back_as_measured)
    fn of_level(value: f32) -> Self;
}

impl Entry for f32 {
    const SIZE: u32 = 4;

    fn list(bytes: &[u8]) -> Vec<f32> {
        bytes.as_chunks().0.iter().map(|bytes| f32::from_le_bytes(*bytes)).collect()
    }

    fn table(bytes: &[u8]) -> Table {
        Table::Reals(Self::list(bytes))
    }

    #[flux_rs::spec(fn(Self, &mut Vec<u8>))]
    fn put(self, out: &mut Vec<u8>) {
        out.extend(self.to_le_bytes());
    }

    fn to_index(self) -> i32 {
        nearest(self)
    }

    fn to_level(self) -> f32 {
        self.clamp(0.0, 1.0)
    }

    fn of_index(value: i32) -> f32 {
        narrow(f64::from(value))
    }

    fn of_level(value: f32) -> f32 {
        value
    }
}

impl Entry for u32 {
    const SIZE: u32 = 4;

    fn list(bytes: &[u8]) -> Vec<u32> {
        bytes.as_chunks().0.iter().map(|bytes| u32::from_le_bytes(*bytes)).collect()
    }

    fn table(bytes: &[u8]) -> Table {
        Table::Words(Self::list(bytes))
    }

    #[flux_rs::spec(fn(Self, &mut Vec<u8>))]
    fn put(self, out: &mut Vec<u8>) {
        out.extend(self.to_le_bytes());
    }

    fn to_index(self) -> i32 {
        self.cast_signed()
    }

    fn of_index(value: i32) -> u32 {
        value.cast_unsigned()
    }

    fn of_level(value: f32) -> u32 {
        unsigned((value * WORD_SCALE).round())
    }
}

impl Entry for u16 {
    const SIZE: u32 = 2;

    fn list(bytes: &[u8]) -> Vec<u16> {
        bytes.as_chunks().0.iter().map(|bytes| u16::from_le_bytes(*bytes)).collect()
    }

    fn table(bytes: &[u8]) -> Table {
        Table::Shorts(Self::list(bytes))
    }

    #[flux_rs::spec(fn(Self, &mut Vec<u8>))]
    fn put(self, out: &mut Vec<u8>) {
        out.extend(self.to_le_bytes());
    }

    fn to_index(self) -> i32 {
        i32::from(self)
    }

    fn of_index(value: i32) -> u16 {
        let [low, high, ..] = value.to_le_bytes();
        u16::from_le_bytes([low, high])
    }

    fn of_level(value: f32) -> u16 {
        u16::of_index(truncated((value * 65535.0).round()))
    }
}
