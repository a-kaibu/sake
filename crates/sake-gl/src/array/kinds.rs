//! 配列の種類と、要素の型。

use super::*;

gl_enum! {
    /// 配列 (glEnableClientState)。
    Array {
        /// 位置。
        Vertex = 0x8074,
        /// 法線。
        Normal = 0x8075,
        /// 色。
        Color = 0x8076,
        /// 色の番号。
        Index = 0x8077,
        /// テクスチャの座標。
        Coord = 0x8078,
        /// 縁。
        Edge = 0x8079,
    }
}

gl_enum! {
    /// 配列の番地の名前 (glGetPointerv)。
    PlaceName {
        /// GL_VERTEX_ARRAY_POINTER。
        Vertex = 0x808e,
        /// GL_NORMAL_ARRAY_POINTER。
        Normal = 0x808f,
        /// GL_COLOR_ARRAY_POINTER。
        Color = 0x8090,
        /// GL_INDEX_ARRAY_POINTER。
        Index = 0x8091,
        /// GL_TEXTURE_COORD_ARRAY_POINTER。
        Coord = 0x8092,
        /// GL_EDGE_FLAG_ARRAY_POINTER。
        Edge = 0x8093,
    }
}

gl_enum! {
    /// 配列の成分の型。
    Kind {
        /// GL_BYTE。
        Byte = 0x1400,
        /// GL_UNSIGNED_BYTE。
        UnsignedByte = 0x1401,
        /// GL_SHORT。
        Short = 0x1402,
        /// GL_UNSIGNED_SHORT。
        UnsignedShort = 0x1403,
        /// GL_INT。
        Int = 0x1404,
        /// GL_UNSIGNED_INT。
        UnsignedInt = 0x1405,
        /// GL_FLOAT。
        Float = 0x1406,
        /// GL_DOUBLE。
        Double = 0x140a,
    }
}

gl_enum! {
    /// 要素の番号の並びの型 (glDrawElements)。
    PickKind {
        /// GL_UNSIGNED_BYTE。
        Byte = 0x1401,
        /// GL_UNSIGNED_SHORT。
        Short = 0x1403,
        /// GL_UNSIGNED_INT。
        Int = 0x1405,
    }
}

impl PickKind {
    /// 一つの番号のバイトの数。
    ///
    /// # 契約
    /// - 後: 型の大きさ @test(picks_are_read_by_their_kind)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn size(self) -> u32 {
        match self {
            PickKind::Byte => 1,
            PickKind::Short => 2,
            PickKind::Int => 4,
        }
    }

    /// 並び `bytes` の番号。
    ///
    /// # 契約
    /// - 後: 符号の無い番号。半端なバイトは捨てる @test(picks_are_read_by_their_kind)
    #[must_use]
    #[flux_rs::spec(fn(Self, &[u8]) -> Vec<u32>)]
    pub fn picks(self, bytes: &[u8]) -> Vec<u32> {
        match self {
            PickKind::Byte => bytes.iter().copied().map(u32::from).collect(),
            PickKind::Short => bytes.as_chunks::<2>().0.iter().map(|pair| u32::from(u16::from_le_bytes(*pair))).collect(),
            PickKind::Int => bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect(),
        }
    }
}

/// 成分の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reading {
    /// 倍率を掛けない。
    Number,
    /// 色の倍率。
    Color,
    /// 法線の倍率。
    Normal,
    /// 汎用の属性の正規化。
    Unit,
}

impl Reading {
    /// 成分 `part` の値。
    ///
    /// # 契約
    /// - 後: [`Component`] の値 @test(elements_become_their_calls)
    pub(super) fn of<T: Component>(self, part: T) -> f32 {
        match self {
            Reading::Number => part.number(),
            Reading::Color => part.color(),
            Reading::Normal => part.normal(),
            Reading::Unit => part.unit(),
        }
    }
}

impl Kind {
    /// 一つの成分のバイトの数。
    ///
    /// # 契約
    /// - 後: 型の大きさ @test(elements_become_their_calls)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn size(self) -> u32 {
        match self {
            Kind::Byte | Kind::UnsignedByte => 1,
            Kind::Short | Kind::UnsignedShort => 2,
            Kind::Int | Kind::UnsignedInt | Kind::Float => 4,
            Kind::Double => 8,
        }
    }

    /// メモリのバイト `bytes` で始まる成分の、`reading` で読んだ値。
    ///
    /// # 契約
    /// - 後: 型の大きさのバイトだけで決まる値 @test(elements_become_their_calls)
    #[flux_rs::spec(fn(Self, [u8; 8], Reading) -> f32)]
    pub(super) fn part(self, bytes: [u8; 8], reading: Reading) -> f32 {
        let [a, b, c, d, ..] = bytes;
        match self {
            Kind::Byte => reading.of(a.cast_signed()),
            Kind::UnsignedByte => reading.of(a),
            Kind::Short => reading.of(i16::from_le_bytes([a, b])),
            Kind::UnsignedShort => reading.of(u16::from_le_bytes([a, b])),
            Kind::Int => reading.of(i32::from_le_bytes([a, b, c, d])),
            Kind::UnsignedInt => reading.of(u32::from_le_bytes([a, b, c, d])),
            Kind::Float => reading.of(f32::from_le_bytes([a, b, c, d])),
            Kind::Double => reading.of(f64::from_le_bytes(bytes)),
        }
    }
}

impl Array {
    /// 渡せる型。
    ///
    /// # 契約
    /// - 後: GL 1.1 の表 2.4 の型 @test(pointers_are_checked_in_order)
    pub(super) const fn kinds(self) -> &'static [Kind] {
        match self {
            Array::Vertex | Array::Coord => &[Kind::Short, Kind::Int, Kind::Float, Kind::Double],
            Array::Normal => &[Kind::Byte, Kind::Short, Kind::Int, Kind::Float, Kind::Double],
            Array::Color => &[Kind::Byte, Kind::UnsignedByte, Kind::Short, Kind::UnsignedShort, Kind::Int, Kind::UnsignedInt, Kind::Float, Kind::Double],
            Array::Index => &[Kind::UnsignedByte, Kind::Short, Kind::Int, Kind::Float, Kind::Double],
            Array::Edge => &[Kind::UnsignedByte],
        }
    }

    /// 渡せる成分の数。
    ///
    /// # 契約
    /// - 後: GL 1.1 の表 2.4 の数 @test(pointers_are_checked_in_order)
    #[flux_rs::spec(fn(Self) -> &[i32])]
    pub(super) const fn sizes(self) -> &'static [i32] {
        match self {
            Array::Vertex => &[2, 3, 4],
            Array::Normal => &[3],
            Array::Color => &[3, 4],
            Array::Index | Array::Edge => &[1],
            Array::Coord => &[1, 2, 3, 4],
        }
    }

    /// 番地の先の並びの初めの姿。
    ///
    /// # 契約
    /// - 後: GL 1.1 の表 6.6 の値 @test(sake::guests glstate::the_default_host_matches_windows)
    pub(super) const fn start(self) -> Track {
        let (size, kind) = match self {
            Array::Vertex | Array::Color | Array::Coord => (4, Kind::Float),
            Array::Normal => (3, Kind::Float),
            Array::Index => (1, Kind::Float),
            Array::Edge => (1, Kind::UnsignedByte),
        };
        Track { size, kind, stride: 0, at: 0, enabled: false, buffer: 0 }
    }

    /// 要素のバイト `bytes` の呼び出し。
    ///
    /// # 契約
    /// - 後: 同じ値を渡す呼び出し。無い成分は 0、位置・色・テクスチャの座標の四つ目は 1 @test(elements_become_their_calls)
    #[flux_rs::spec(fn(Self, Kind, &[u8]) -> Command)]
    pub(super) fn command(self, kind: Kind, bytes: &[u8]) -> Command {
        let reading = match self {
            Array::Color => Reading::Color,
            Array::Normal => Reading::Normal,
            Array::Vertex | Array::Index | Array::Coord | Array::Edge => Reading::Number,
        };
        let mut values = [0.0, 0.0, 0.0, 1.0];
        for (value, part) in values.iter_mut().zip(bytes.chunks(crate::number::index(kind.size()))) {
            let mut word = [0; 8];
            for (to, from) in word.iter_mut().zip(part) {
                *to = *from;
            }
            *value = kind.part(word, reading);
        }
        let [x, y, z, _] = values;
        match self {
            Array::Vertex => Command::Vertex(values),
            Array::Normal => Command::Normal([x, y, z]),
            Array::Color => Command::Color(values),
            Array::Index => Command::Index(x),
            Array::Coord => Command::TexCoord(values),
            Array::Edge => Command::Edge(bytes.first().copied().absent(Absent::PastEnd, 0)),
        }
    }
}
