//! 頂点の配列: ゲストのメモリの並びの覚え方と、要素の呼び出しへの直し方 (kikizake の GL.ARRAY、Windows 実機)。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use crate::state::{TEXTURE0, TEXTURE1, UNITS};
use crate::buffer::{Bindings, Source};
use crate::command::Command;
use crate::component::Component;
use crate::context::Context;
use crate::error::GlError;
use crate::names::gl_enum;
use crate::pixel::Store;

/// 頂点の配列の積み場の深さ (GL_MAX_CLIENT_ATTRIB_STACK_DEPTH)。
pub const CLIENT_DEPTH: usize = 16;
/// 積むものを選ぶビット: 画像の並び (GL_CLIENT_PIXEL_STORE_BIT)。
const PIXEL_STORE_BIT: u32 = 1;
/// 積むものを選ぶビット: 頂点の配列 (GL_CLIENT_VERTEX_ARRAY_BIT)。
const VERTEX_ARRAY_BIT: u32 = 2;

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
enum Reading {
    /// 倍率を掛けない。
    Number,
    /// 色の倍率。
    Color,
    /// 法線の倍率。
    Normal,
}

impl Reading {
    /// 成分 `part` の値。
    ///
    /// # 契約
    /// - 後: [`Component`] の値 @test(elements_become_their_calls)
    fn of<T: Component>(self, part: T) -> f32 {
        match self {
            Reading::Number => part.number(),
            Reading::Color => part.color(),
            Reading::Normal => part.normal(),
        }
    }
}

impl Kind {
    /// 一つの成分のバイトの数。
    ///
    /// # 契約
    /// - 後: 型の大きさ @test(elements_become_their_calls)
    #[flux_rs::spec(fn(Self) -> u32)]
    const fn size(self) -> u32 {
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
    fn part(self, bytes: [u8; 8], reading: Reading) -> f32 {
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
    const fn kinds(self) -> &'static [Kind] {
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
    const fn sizes(self) -> &'static [i32] {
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
    const fn start(self) -> Track {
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
    fn command(self, kind: Kind, bytes: &[u8]) -> Command {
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

/// 一つの配列の、ゲストのメモリの並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Track {
    /// 一つの要素の成分の数。
    #[save(1)]
    pub size: i32,
    /// 成分の型。
    #[save(2)]
    pub kind: Kind,
    /// 要素の間のバイトの数。0 は詰めた並び。
    #[save(3)]
    pub stride: i32,
    /// 初めの要素の番地。
    #[save(4)]
    pub at: u32,
    /// glEnableClientState で使うことにしたか。
    #[save(5)]
    pub enabled: bool,
    /// 並びを置いたバッファの名前。0 はゲストのメモリで、他は [`Track::at`] がバッファの中の位置。
    #[save(6, absent = 0)]
    pub buffer: u32,
}

impl Track {
    /// 一つの要素のバイトの数。
    ///
    /// # 契約
    /// - 後: 成分の数と型の大きさの積 @test(elements_become_their_calls)
    #[flux_rs::spec(fn(&Self) -> u32)]
    const fn len(&self) -> u32 {
        self.size.unsigned_abs().saturating_mul(self.kind.size())
    }

    /// 要素 `element` の番地。
    ///
    /// # 契約
    /// - 後: 32 ビットで回る番地 @test(elements_become_their_calls) @kani(gl_array_places)
    #[flux_rs::spec(fn(&Self, u32) -> u32)]
    const fn place(&self, element: u32) -> u32 {
        let stride = if self.stride == 0 { self.len() } else { self.stride.cast_unsigned() };
        self.at.wrapping_add(element.wrapping_mul(stride))
    }
}

/// 一つにまとめた並びの形 (glInterleavedArrays)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Weave {
    /// テクスチャの座標の成分の数。
    coord: Option<i32>,
    /// 色の成分の数と型。
    color: Option<(i32, Kind)>,
    /// 法線があるか。
    normal: bool,
    /// 位置の成分の数。
    vertex: i32,
}

impl Weave {
    /// 語 `form` の形。
    ///
    /// # 契約
    /// - 拒む: GL_V2F から GL_T4F_C4F_N3F_V4F の外の語は `None`
    /// - 後: GL 1.1 の表 2.5 の形 @test(woven_arrays_follow_their_form)
    #[flux_rs::spec(fn(u32) -> Option<Weave>)]
    const fn new(form: u32) -> Option<Weave> {
        let (coord, color, normal, vertex) = match form {
            0x2a20 => (None, None, false, 2),
            0x2a21 => (None, None, false, 3),
            0x2a22 => (None, Some((4, Kind::UnsignedByte)), false, 2),
            0x2a23 => (None, Some((4, Kind::UnsignedByte)), false, 3),
            0x2a24 => (None, Some((3, Kind::Float)), false, 3),
            0x2a25 => (None, None, true, 3),
            0x2a26 => (None, Some((4, Kind::Float)), true, 3),
            0x2a27 => (Some(2), None, false, 3),
            0x2a28 => (Some(4), None, false, 4),
            0x2a29 => (Some(2), Some((4, Kind::UnsignedByte)), false, 3),
            0x2a2a => (Some(2), Some((3, Kind::Float)), false, 3),
            0x2a2b => (Some(2), None, true, 3),
            0x2a2c => (Some(2), Some((4, Kind::Float)), true, 3),
            0x2a2d => (Some(4), Some((4, Kind::Float)), true, 4),
            _ => return None,
        };
        Some(Weave { coord, color, normal, vertex })
    }
}

/// 並びの形の引数 (glVertexPointer など)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// 一つの要素の成分の数。
    pub size: i32,
    /// 成分の型の語。
    pub kind: u32,
    /// 要素の間のバイトの数。
    pub stride: i32,
}

/// 一つにまとめた並びの引数 (glInterleavedArrays)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Woven {
    /// 形の語。
    pub form: u32,
    /// 要素の間のバイトの数。
    pub stride: i32,
}

/// 形の表の最後の語 (GL_T4F_C4F_N4F_V4F)。
const LAST_FORM: u32 = 0x2a2d;

impl Woven {
    /// 形の語が表の後か。Windows は表の後の語を拒まず、表の後のメモリを形として読む。
    ///
    /// # 契約
    /// - 後: [`LAST_FORM`] より大きい語だけ `true` @test(forms_past_the_table_are_told_apart)
    #[must_use]
    #[flux_rs::spec(fn(Woven) -> bool)]
    pub const fn is_past_table(self) -> bool {
        self.form > LAST_FORM
    }
}

/// 六つの配列。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Arrays {
    /// 位置。
    #[save(1)]
    vertex: Track,
    /// 法線。
    #[save(2)]
    normal: Track,
    /// 色。
    #[save(3)]
    color: Track,
    /// 色の番号。
    #[save(4)]
    index: Track,
    /// テクスチャの座標。
    #[save(5)]
    coord: Track,
    /// 縁。
    #[save(6)]
    edge: Track,
    /// 束ねたバッファ。
    #[save(7, absent = Bindings::default())]
    pub bound: Bindings,
    /// 単位 1 のテクスチャの座標 (`coord` は単位 0)。
    #[save(8, absent = Array::Coord.start())]
    other_coord: Track,
    /// テクスチャの座標の配列の呼び出しが向く単位 (glClientActiveTexture)。
    #[save(9, absent = 0)]
    pub unit: u32,
}



/// 要素の呼び出しの順。位置は最後。
const ORDER: [Array; 6] = [Array::Edge, Array::Coord, Array::Color, Array::Index, Array::Normal, Array::Vertex];

impl Arrays {
    /// 文脈を作ったときの配列。
    pub const START: Arrays = Arrays { vertex: Array::Vertex.start(), normal: Array::Normal.start(), color: Array::Color.start(), index: Array::Index.start(), coord: Array::Coord.start(), edge: Array::Edge.start(), bound: Bindings { array: 0, element: 0 }, other_coord: Array::Coord.start(), unit: 0 };

    /// 配列 `array`。
    ///
    /// # 契約
    /// - 後: 覚えている並び @test(pointers_are_checked_in_order)
    #[must_use]
    pub const fn get(&self, array: Array) -> &Track {
        match array {
            Array::Vertex => &self.vertex,
            Array::Normal => &self.normal,
            Array::Color => &self.color,
            Array::Index => &self.index,
            Array::Coord if self.unit == 0 => &self.coord,
            Array::Coord => &self.other_coord,
            Array::Edge => &self.edge,
        }
    }

    /// 書き換える配列 `array`。
    ///
    /// # 契約
    /// - 後: [`Arrays::get`] と同じ並び @test(pointers_are_checked_in_order)
    const fn track(&mut self, array: Array) -> &mut Track {
        match array {
            Array::Vertex => &mut self.vertex,
            Array::Normal => &mut self.normal,
            Array::Color => &mut self.color,
            Array::Index => &mut self.index,
            Array::Coord if self.unit == 0 => &mut self.coord,
            Array::Coord => &mut self.other_coord,
            Array::Edge => &mut self.edge,
        }
    }

    /// 配列の番地 `name` (glGetPointerv)。
    ///
    /// # 契約
    /// - 後: 最後に渡された番地 @test(pointers_are_checked_in_order)
    #[must_use]
    #[flux_rs::spec(fn(&Self, PlaceName) -> u32)]
    pub const fn place(&self, name: PlaceName) -> u32 {
        let array = match name {
            PlaceName::Vertex => Array::Vertex,
            PlaceName::Normal => Array::Normal,
            PlaceName::Color => Array::Color,
            PlaceName::Index => Array::Index,
            PlaceName::Coord => Array::Coord,
            PlaceName::Edge => Array::Edge,
        };
        self.get(array).at
    }

    /// 座標の配列の呼び出しを、単位の語 `word` の単位に向ける (glClientActiveTexture)。
    ///
    /// # 契約
    /// - 拒む: 単位の外の語は [`GlError::InvalidEnum`]
    /// - 後: [`Arrays::unit`] がその番号 @test(sake-gl array::tests::each_unit_has_its_own_coordinates)
    /// - 失敗: 何も変えない @test(sake-gl array::tests::each_unit_has_its_own_coordinates)
    pub fn point_unit(&mut self, word: u32) -> Result<(), GlError> {
        self.unit = word.checked_sub(TEXTURE0).filter(|unit| *unit < UNITS).ok_or(GlError::InvalidEnum)?;
        Ok(())
    }

    /// 配列 `array` を使うかを `enabled` にする (glEnableClientState)。
    ///
    /// # 契約
    /// - 後: その配列だけが変わる @test(woven_arrays_follow_their_form)
    pub const fn enable(&mut self, array: Array, enabled: bool) {
        self.track(array).enabled = enabled;
    }

    /// 配列 `array` の並びを覚える (glVertexPointer など)。
    ///
    /// # 契約
    /// - 拒む: 渡せない型は [`GlError::InvalidEnum`]、その後で、渡せない成分の数と負の間は [`GlError::InvalidValue`]
    /// - 後: その配列の並びだけが変わり、使うかは同じ @test(pointers_are_checked_in_order)
    /// - 失敗: 何も変えない @test(pointers_are_checked_in_order)
    #[flux_rs::spec(fn(&mut Self, Array, Shape, u32) -> Result<(), GlError>)]
    pub fn point(&mut self, array: Array, Shape { size, kind, stride }: Shape, at: u32) -> Result<(), GlError> {
        let kind = Kind::new(kind).filter(|kind| array.kinds().contains(kind)).ok_or(GlError::InvalidEnum)?;
        if !array.sizes().contains(&size) || stride < 0 {
            return Err(GlError::InvalidValue);
        }
        let buffer = self.bound.array;
        let track = self.track(array);
        *track = Track { size, kind, stride, at, enabled: track.enabled, buffer };
        Ok(())
    }

    /// 一つにまとめた並びを、六つの配列に分けて覚える (glInterleavedArrays)。
    ///
    /// # 契約
    /// - 拒む: 知らない形は [`GlError::InvalidEnum`]、その後で、負の間は [`GlError::InvalidValue`]
    /// - 後: 形にある配列は使い、他は使わない。形に無い配列の並びは同じ @test(woven_arrays_follow_their_form)
    /// - 失敗: 何も変えない @test(woven_arrays_follow_their_form)
    #[flux_rs::spec(fn(&mut Self, Woven, u32) -> Result<(), GlError>)]
    pub fn weave(&mut self, Woven { form, stride }: Woven, at: u32) -> Result<(), GlError> {
        let weave = Weave::new(form).ok_or(GlError::InvalidEnum)?;
        if stride < 0 {
            return Err(GlError::InvalidValue);
        }
        let parts = [
            (Array::Coord, weave.coord.map(|size| (size, Kind::Float))),
            (Array::Color, weave.color),
            (Array::Normal, weave.normal.then_some((3, Kind::Float))),
            (Array::Vertex, Some((weave.vertex, Kind::Float))),
        ];
        self.edge.enabled = false;
        self.index.enabled = false;
        let buffer = self.bound.array;
        let mut next = at;
        for (array, part) in parts {
            let track = self.track(array);
            track.enabled = part.is_some();
            if let Some((size, kind)) = part {
                *track = Track { size, kind, stride, at: next, enabled: true, buffer };
                next = next.wrapping_add(track.len());
            }
        }
        if stride == 0 {
            let whole = next.wrapping_sub(at).cast_signed();
            for (array, part) in parts {
                if part.is_some() {
                    self.track(array).stride = whole;
                }
            }
        }
        Ok(())
    }

    /// 消したバッファ `name` を指す束ねと並びを、無しに戻す (glDeleteBuffers)。
    ///
    /// # 契約
    /// - 後: `name` を指すものは 0、他はそのまま @test(deleted_buffers_are_dropped_from_the_arrays)
    pub fn forget(&mut self, name: u32) {
        self.bound.forget(name);
        for array in ORDER {
            let track = self.track(array);
            if track.buffer == name {
                track.buffer = 0;
            }
        }
        for track in [&mut self.coord, &mut self.other_coord] {
            if track.buffer == name {
                track.buffer = 0;
            }
        }
    }

    /// 要素 `element` の呼び出しを、`read` で読んだ値から作って `made` の後に足す (glArrayElement)。
    ///
    /// # 契約
    /// - 拒む: `read` の拒む番地では、その答え
    /// - 後: 使う配列の要素を [`ORDER`] の順に読んだ呼び出し @test(elements_become_their_calls)
    /// - 失敗: 変えうる made — 読めない配列より前の呼び出しが残る @test(elements_become_their_calls)
    #[flux_rs::spec(fn<E, R>(&Self, u32, &mut R, &mut Vec<Command>) -> Result<(), E>)]
    pub fn element<E, R: FnMut(Source, &mut [u8]) -> Result<(), E>>(&self, element: u32, read: &mut R, made: &mut Vec<Command>) -> Result<(), E> {
        for array in ORDER {
            // テクスチャの座標は、向いている単位によらず両方の単位を読む。
            let tracks = match array {
                Array::Coord => [Some((&self.coord, 0)), Some((&self.other_coord, 1))],
                Array::Vertex | Array::Normal | Array::Color | Array::Index | Array::Edge => [Some((self.get(array), 0)), None],
            };
            for (track, unit) in tracks.into_iter().flatten() {
                if !track.enabled {
                    continue;
                }
                let mut bytes = [0; 32];
                let (part, _) = bytes.split_at_mut_checked(crate::number::index(track.len())).absent_default(Absent::OutOfRange);
                read(Source { buffer: track.buffer, at: track.place(element) }, part)?;
                let command = array.command(track.kind, part);
                made.push(if let Command::TexCoord(coords) = command && unit == 1 { Command::MultiTexCoord(TEXTURE1, coords) } else { command });
            }
        }
        Ok(())
    }
}

/// glPushClientAttrib の積んだもの。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub(crate) struct Saved {
    /// 戻すものを選ぶビット。
    #[save(1)]
    mask: u32,
    /// 頂点の配列。
    #[save(2)]
    arrays: Arrays,
    /// 渡す画像の並び。
    #[save(3)]
    unpack: Store,
    /// 受け取る画像の並び。
    #[save(4)]
    pack: Store,
}

impl Context {
    /// 頂点の配列と画像の並びを積む (glPushClientAttrib)。
    ///
    /// # 契約
    /// - 拒む: 積み場が一杯なら [`GlError::StackOverflow`]
    /// - 後: 今の配列と画像の並びと `mask` を積む @test(client_state_comes_back)
    /// - 失敗: 何も変えない @test(client_state_comes_back)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), GlError>)]
    pub fn push_client(&mut self, mask: u32) -> Result<(), GlError> {
        if self.client.len() >= CLIENT_DEPTH {
            return Err(GlError::StackOverflow);
        }
        self.client.push(Saved { mask, arrays: self.arrays, unpack: self.unpack, pack: self.pack });
        Ok(())
    }

    /// 最後に積んだ頂点の配列と画像の並びを戻す (glPopClientAttrib)。
    ///
    /// # 契約
    /// - 拒む: 積んだものが無ければ [`GlError::StackUnderflow`]
    /// - 後: 積んだときの `mask` のビットの選ぶものだけが戻る @test(client_state_comes_back)
    /// - 失敗: 何も変えない @test(client_state_comes_back)
    pub fn pop_client(&mut self) -> Result<(), GlError> {
        let Saved { mask, arrays, unpack, pack } = self.client.pop().ok_or(GlError::StackUnderflow)?;
        if mask & VERTEX_ARRAY_BIT != 0 {
            self.arrays = arrays;
        }
        if mask & PIXEL_STORE_BIT != 0 {
            (self.unpack, self.pack) = (unpack, pack);
        }
        Ok(())
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
