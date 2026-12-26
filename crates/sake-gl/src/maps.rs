//! 画素の値の表 (glPixelMap、kikizake の opengl の transfer-maps-*、Windows 実機)。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use crate::component::Component;
use crate::error::GlError;
use crate::names::gl_enum;
use crate::number::{index, index_word, narrow, nearest, truncated, unsigned};

gl_enum! {
    /// 表の名前。
    MapName {
        /// 色の番号から色の番号へ。
        IndexToIndex = 0xc70,
        /// ステンシルの値からステンシルの値へ。
        StencilToStencil = 0xc71,
        /// 色の番号から赤へ。
        IndexToRed = 0xc72,
        /// 色の番号から緑へ。
        IndexToGreen = 0xc73,
        /// 色の番号から青へ。
        IndexToBlue = 0xc74,
        /// 色の番号からアルファへ。
        IndexToAlpha = 0xc75,
        /// 赤から赤へ。
        RedToRed = 0xc76,
        /// 緑から緑へ。
        GreenToGreen = 0xc77,
        /// 青から青へ。
        BlueToBlue = 0xc78,
        /// アルファからアルファへ。
        AlphaToAlpha = 0xc79,
    }
}

/// 一つの表の最も多い数 (GL_MAX_PIXEL_MAP_TABLE)。
pub const MOST_ENTRIES: u32 = 65536;

/// glPixelMapuiv・glGetPixelMapuiv の成分の倍率 (2^32 より単精度の 9 段小さい)。
const WORD_SCALE: f32 = f32::from_bits(0x4f7f_fff7);

/// 渡された表の値。
#[derive(Clone, Debug, PartialEq, Save)]
pub enum Table {
    /// 単精度 (glPixelMapfv)。
    #[save(1)]
    Reals(#[save(1)] Vec<f32>),
    /// 32 ビット (glPixelMapuiv)。
    #[save(2)]
    Words(#[save(1)] Vec<u32>),
    /// 16 ビット (glPixelMapusv)。
    #[save(3)]
    Shorts(#[save(1)] Vec<u16>),
}

/// ゲストの渡す表の値の型 (単精度・32 ビット・16 ビット)。
pub trait Entry: Component {
    /// 一つの値のバイトの数。
    const SIZE: u32;

    /// 並んだバイトの値。
    ///
    /// # 契約
    /// - 後: 小さい端の順の値の並び @test(entries_come_back_as_measured)
    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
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
    /// - 変える: out
    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    #[flux_rs::spec(fn(Self, &mut Vec<u8>))]
    fn put(self, out: &mut Vec<u8>);

    /// 番号の表の値。
    ///
    /// # 契約
    /// - 後: 整数は同じビット、小数は四捨五入 @test(entries_come_back_as_measured)
    ///
    /// 篩型で絞らない: ゲストの渡すどの値でも
    fn to_index(self) -> i32;

    /// 成分の表の値。
    ///
    /// # 契約
    /// - 後: 整数は倍率を掛けた値 (32 ビットの最も大きい値は 1 を少し超える)、小数は 0 から 1 に止めた値 @test(entries_come_back_as_measured)
    ///
    /// 篩型で絞らない: ゲストの渡すどの値でも
    fn to_level(self) -> f32 {
        self.color()
    }

    /// 番号 `value` を読み出した値。
    ///
    /// # 契約
    /// - 後: 整数は下のビット、小数は最も近い値 @test(entries_come_back_as_measured)
    ///
    /// 篩型で絞らない: どの番号でも
    fn of_index(value: i32) -> Self;

    /// 成分 `value` を読み出した値。
    ///
    /// # 契約
    /// - 後: 倍率を掛けて四捨五入した整数か、同じ小数 @test(entries_come_back_as_measured)
    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    fn of_level(value: f32) -> Self;
}

impl Entry for f32 {
    const SIZE: u32 = 4;

    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    fn list(bytes: &[u8]) -> Vec<f32> {
        bytes.as_chunks().0.iter().map(|bytes| f32::from_le_bytes(*bytes)).collect()
    }

    fn table(bytes: &[u8]) -> Table {
        Table::Reals(Self::list(bytes))
    }

    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    #[flux_rs::spec(fn(Self, &mut Vec<u8>))]
    fn put(self, out: &mut Vec<u8>) {
        out.extend(self.to_le_bytes());
    }

    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    fn to_index(self) -> i32 {
        nearest(self)
    }

    ///
    /// 篩型で絞らない: どの値でも (端で止める)
    fn to_level(self) -> f32 {
        self.clamp(0.0, 1.0)
    }

    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    fn of_index(value: i32) -> f32 {
        narrow(f64::from(value))
    }

    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    fn of_level(value: f32) -> f32 {
        value
    }
}

impl Entry for u32 {
    const SIZE: u32 = 4;

    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    fn list(bytes: &[u8]) -> Vec<u32> {
        bytes.as_chunks().0.iter().map(|bytes| u32::from_le_bytes(*bytes)).collect()
    }

    fn table(bytes: &[u8]) -> Table {
        Table::Words(Self::list(bytes))
    }

    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    #[flux_rs::spec(fn(Self, &mut Vec<u8>))]
    fn put(self, out: &mut Vec<u8>) {
        out.extend(self.to_le_bytes());
    }

    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    fn to_index(self) -> i32 {
        self.cast_signed()
    }

    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    fn of_index(value: i32) -> u32 {
        value.cast_unsigned()
    }

    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    fn of_level(value: f32) -> u32 {
        unsigned((value * WORD_SCALE).round())
    }
}

impl Entry for u16 {
    const SIZE: u32 = 2;

    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    fn list(bytes: &[u8]) -> Vec<u16> {
        bytes.as_chunks().0.iter().map(|bytes| u16::from_le_bytes(*bytes)).collect()
    }

    fn table(bytes: &[u8]) -> Table {
        Table::Shorts(Self::list(bytes))
    }

    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    #[flux_rs::spec(fn(Self, &mut Vec<u8>))]
    fn put(self, out: &mut Vec<u8>) {
        out.extend(self.to_le_bytes());
    }

    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    fn to_index(self) -> i32 {
        i32::from(self)
    }

    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    fn of_index(value: i32) -> u16 {
        let [low, high, ..] = value.to_le_bytes();
        u16::from_le_bytes([low, high])
    }

    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    fn of_level(value: f32) -> u16 {
        u16::of_index(truncated((value * 65535.0).round()))
    }
}

/// 名前の選ぶ表。
enum Slot<'a> {
    /// 番号の表。
    Indexes(&'a Vec<i32>),
    /// 成分 (0 から 1) の表。
    Levels(&'a Vec<f32>),
}

/// 十個の表。初めはどれも 0 一つ。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Maps {
    /// 番号とステンシルの表。
    #[save(1)]
    indexes: [Vec<i32>; 2],
    /// 番号から成分への表 (赤・緑・青・アルファ)。
    #[save(2)]
    colors: [Vec<f32>; 4],
    /// 成分から成分への表 (赤・緑・青・アルファ)。
    #[save(3)]
    levels: [Vec<f32>; 4],
}

impl Default for Maps {
    fn default() -> Maps {
        Maps { indexes: core::array::from_fn(|_| vec![0]), colors: core::array::from_fn(|_| vec![0.0]), levels: core::array::from_fn(|_| vec![0.0]) }
    }
}

impl MapName {
    /// 番号で引く表か (数は 2 の冪だけ)。
    ///
    /// # 契約
    /// - 後: 初めの六つなら真 @test(sizes_are_checked)
    const fn by_index(self) -> bool {
        match self {
            MapName::IndexToIndex | MapName::StencilToStencil | MapName::IndexToRed | MapName::IndexToGreen | MapName::IndexToBlue | MapName::IndexToAlpha => true,
            MapName::RedToRed | MapName::GreenToGreen | MapName::BlueToBlue | MapName::AlphaToAlpha => false,
        }
    }

    /// glPixelMap の、表の名前と数を確かめる。
    ///
    /// # 契約
    /// - 拒む: 知らない語は [`GlError::InvalidEnum`]、0 から [`MOST_ENTRIES`] の外の数と、番号で引く表の 2 の冪でない数は [`GlError::InvalidValue`]
    /// - 後: 名前と数 @test(sizes_are_checked)
    ///
    /// 篩型で絞らない: ゲストの渡すどの語と数でも (外は拒む)
    pub fn sized(word: u32, count: i32) -> Result<(MapName, u32), GlError> {
        let name = MapName::new(word).ok_or(GlError::InvalidEnum)?;
        let count = u32::try_from(count).ok().filter(|count| *count <= MOST_ENTRIES).ok_or(GlError::InvalidValue)?;
        if name.by_index() && !count.is_power_of_two() {
            return Err(GlError::InvalidValue);
        }
        Ok((name, count))
    }
}

impl Maps {
    /// 表 `name`。
    ///
    /// # 契約
    /// - 後: 名前の表 @test(tables_are_read_back)
    const fn slot(&self, name: MapName) -> Slot<'_> {
        let ([index, stencil], [index_red, index_green, index_blue, index_alpha], [red, green, blue, alpha]) = (&self.indexes, &self.colors, &self.levels);
        match name {
            MapName::IndexToIndex => Slot::Indexes(index),
            MapName::StencilToStencil => Slot::Indexes(stencil),
            MapName::IndexToRed => Slot::Levels(index_red),
            MapName::IndexToGreen => Slot::Levels(index_green),
            MapName::IndexToBlue => Slot::Levels(index_blue),
            MapName::IndexToAlpha => Slot::Levels(index_alpha),
            MapName::RedToRed => Slot::Levels(red),
            MapName::GreenToGreen => Slot::Levels(green),
            MapName::BlueToBlue => Slot::Levels(blue),
            MapName::AlphaToAlpha => Slot::Levels(alpha),
        }
    }

    /// 表 `name` を `table` の値にする (glPixelMap)。
    ///
    /// # 契約
    /// - 後: 型ごとに [`Maps::set`] の通り @test(tables_are_read_back)
    pub fn fill(&mut self, name: MapName, table: &Table) {
        match table {
            Table::Reals(values) => self.set(name, values),
            Table::Words(values) => self.set(name, values),
            Table::Shorts(values) => self.set(name, values),
        }
    }

    /// 表 `name` を `values` にする。
    ///
    /// # 契約
    /// - 後: 値の並びの表。空なら 0 一つ @test(tables_are_read_back)
    #[flux_rs::spec(fn<T>(&mut Self, MapName, &[T]))]
    pub fn set<T: Entry>(&mut self, name: MapName, values: &[T]) {
        let ([index, stencil], [index_red, index_green, index_blue, index_alpha], [red, green, blue, alpha]) = (&mut self.indexes, &mut self.colors, &mut self.levels);
        let levels = match name {
            MapName::IndexToIndex | MapName::StencilToStencil => {
                let table = if name == MapName::IndexToIndex { index } else { stencil };
                *table = if values.is_empty() { vec![0] } else { values.iter().map(|value| value.to_index()).collect() };
                return;
            }
            MapName::IndexToRed => index_red,
            MapName::IndexToGreen => index_green,
            MapName::IndexToBlue => index_blue,
            MapName::IndexToAlpha => index_alpha,
            MapName::RedToRed => red,
            MapName::GreenToGreen => green,
            MapName::BlueToBlue => blue,
            MapName::AlphaToAlpha => alpha,
        };
        *levels = if values.is_empty() { vec![0.0] } else { values.iter().map(|value| value.to_level()).collect() };
    }

    /// 表 `name` の値 (glGetPixelMap)。
    ///
    /// # 契約
    /// - 後: [`Maps::set`] した数の、`T` にした値 @test(tables_are_read_back)
    #[must_use]
    pub fn get<T: Entry>(&self, name: MapName) -> Vec<T> {
        match self.slot(name) {
            Slot::Indexes(table) => table.iter().map(|value| T::of_index(*value)).collect(),
            Slot::Levels(table) => table.iter().map(|value| T::of_level(*value)).collect(),
        }
    }

    /// 表 `name` の数 (GL_PIXEL_MAP_*_SIZE)。
    ///
    /// # 契約
    /// - 後: 値の数 (1 から [`MOST_ENTRIES`]) @test(tables_are_read_back)
    ///
    /// 篩型で絞らない: 数の上限は [`MapName::sized`] が守る
    #[must_use]
    pub const fn size(&self, name: MapName) -> usize {
        match self.slot(name) {
            Slot::Indexes(table) => table.len(),
            Slot::Levels(table) => table.len(),
        }
    }

    /// 番号 `value` を番号の表で変えた値。`stencil` ならステンシルの表。
    ///
    /// # 契約
    /// - 後: 表の、番号の下のビットの所の値 @test(lookups_wrap_and_stop)
    #[must_use]
    pub fn index(&self, stencil: bool, value: f64) -> f64 {
        let [indexes, stencils] = &self.indexes;
        f64::from(entry(if stencil { stencils } else { indexes }, value))
    }

    /// 番号 `value` の色。
    ///
    /// # 契約
    /// - 後: 四つの表の、番号の下のビットの所の値 @test(lookups_wrap_and_stop)
    ///
    /// 篩型で絞らない: どの番号でも
    #[must_use]
    pub fn color(&self, value: f64) -> [f32; 4] {
        let [red, green, blue, alpha] = &self.colors;
        [red, green, blue, alpha].map(|table| entry(table, value))
    }

    /// 成分 `color` (0 から 1) を成分の表で変えた色。
    ///
    /// # 契約
    /// - 後: 表の、数を掛けて切り捨てた所の値。1 は最後の値 @test(lookups_wrap_and_stop)
    ///
    /// 篩型で絞らない: どの色でも (0 から 1 に止める)
    #[must_use]
    pub fn levels(&self, color: [f64; 4]) -> [f64; 4] {
        let ([red, green, blue, alpha], [red_table, green_table, blue_table, alpha_table]) = (color, &self.levels);
        [level(red_table, red), level(green_table, green), level(blue_table, blue), level(alpha_table, alpha)]
    }
}

/// 表 `table` の、番号 `value` の下のビットの所の値。
///
/// # 契約
/// - 後: 番号を整数にし、表の数より 1 小さい数とのビットの積の所の値 @test(lookups_wrap_and_stop)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
fn entry<T: Copy + Default>(table: &[T], value: f64) -> T {
    table.get(index(index_word(value)) & table.len().saturating_sub(1)).copied().absent_default(Absent::Empty)
}

/// 表 `table` の、成分 `value` の所の値。
///
/// # 契約
/// - 後: 成分に表の数を掛けて切り捨てた所 (最後まで) の値 @test(lookups_wrap_and_stop)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
fn level(table: &[f32], value: f64) -> f64 {
    let size = u32::try_from(table.len()).ok();
    let held = size.and_then(|size| table.get(index(index_word(value.clamp(0.0, 1.0) * f64::from(size)))).or(table.last()));
    f64::from(held.copied().absent(Absent::PastEnd, 0.0))
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::{Entry, MapName, Maps};
    use crate::error::GlError;

    /// 値の並びをバイトにして、また値の並びにしたもの。
    fn through<T: Entry>(values: &[T]) -> (usize, Vec<T>) {
        let mut bytes = Vec::new();
        for value in values {
            value.put(&mut bytes);
        }
        (bytes.len(), T::list(&bytes))
    }

    #[test]
    fn entries_come_back_as_measured() {
        assert_eq!((through(&[1.5f32, -2.0]), through(&[1u32, 0xffee_ddcc]), through(&[1u16, 0xfedc, 7])), ((8, vec![1.5, -2.0]), (8, vec![1, 0xffee_ddcc]), (6, vec![1, 0xfedc, 7])));
        for word in 0..=u16::MAX {
            assert_eq!((u16::of_index(word.to_index()), u16::of_level(crate::component::Component::color(word))), (word, word));
        }
        assert_eq!((2.5f32.to_index(), f32::of_index(-3), f32::of_level(0.25)), (3, -3.0, 0.25));
        assert_eq!((u32::MAX.to_index(), u32::of_index(-1), u32::of_level(1.0)), (-1, u32::MAX, 0xffff_f700));
        assert_eq!([0, 0x8000_0000, u32::MAX, 0x1234_5678].map(|word| u32::of_level(word.to_level())), [0, 0x7fff_ff80, 0xffff_ff00, 0x1234_5680]);
        assert_eq!([1.5f32, -2.0].map(f32::to_level), [1.0, 0.0]);
    }

    #[test]
    fn sizes_are_checked() {
        assert_eq!(MapName::sized(0xc7a, -1), Err(GlError::InvalidEnum));
        assert_eq!([-1, 65537, 3, 0].map(|count| MapName::sized(0xc75, count)), [Err(GlError::InvalidValue); 4]);
        assert_eq!([MapName::sized(0xc75, 65536), MapName::sized(0xc76, 3), MapName::sized(0xc76, 0)], [Ok((MapName::IndexToAlpha, 65536)), Ok((MapName::RedToRed, 3)), Ok((MapName::RedToRed, 0))]);
    }

    #[test]
    fn tables_are_read_back() {
        let mut maps = Maps::default();
        for (place, name) in MapName::ALL.iter().enumerate() {
            assert_eq!((maps.size(*name), maps.get::<f32>(*name)), (1, vec![0.0]));
            let value = [0.125, 0.25, 0.5, 1.0].map(|value| value * if place < 2 { 64.0 } else { 1.0 });
            maps.set(*name, &value);
            assert_eq!(maps.get::<f32>(*name), value);
            assert_eq!(maps.size(*name), 4);
        }
        let bytes = [1, 0, 2, 0];
        for (table, value) in [(u16::table(&bytes), vec![1, 2]), (u32::table(&bytes), vec![0x2_0001]), (f32::table(&5.0f32.to_le_bytes()), vec![5])] {
            maps.fill(MapName::IndexToIndex, &table);
            assert_eq!(maps.get::<u32>(MapName::IndexToIndex), value);
        }
        maps.set::<u16>(MapName::RedToRed, &[]);
        maps.set::<u32>(MapName::IndexToIndex, &[]);
        assert_eq!((maps.get::<f32>(MapName::RedToRed), maps.get::<u32>(MapName::IndexToIndex)), (vec![0.0], vec![0]));
    }

    #[test]
    fn lookups_wrap_and_stop() {
        let mut maps = Maps::default();
        maps.set(MapName::IndexToIndex, &[5u16, 6, 7, 8]);
        maps.set(MapName::StencilToStencil, &[9u16]);
        maps.set(MapName::IndexToGreen, &[0.25f32, 0.5]);
        maps.set(MapName::BlueToBlue, &[0.25f32, 0.5, 0.75]);
        assert_eq!([maps.index(false, 6.9), maps.index(false, -1.0), maps.index(true, 200.0)], [7.0, 8.0, 9.0]);
        assert_eq!(maps.color(3.0), [0.0, 0.5, 0.0, 0.0]);
        assert_eq!([0.0, 0.5, 0.7, 1.0].map(|blue| maps.levels([0.0, 0.0, blue, 0.0])[2]), [0.25, 0.5, 0.75, 0.75]);
    }
}
