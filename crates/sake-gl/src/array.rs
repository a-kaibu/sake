//! 頂点の配列: ゲストのメモリの並びの覚え方と、要素の呼び出しへの直し方 (kikizake の GL.ARRAY、Windows 実機)。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use crate::state::{MOST_ATTRIBUTES, TEXTURE0, UNITS, coordinate_unit};
use crate::buffer::{Bindings, Source};
use crate::command::Command;
use crate::component::Component;
use crate::error::GlError;
use crate::names::gl_enum;

pub mod calls;
pub mod draw;
mod attribute;
mod kinds;
mod weave;

pub use kinds::{Array, Kind, PickKind, PlaceName};
pub use attribute::{Attribute, Pointing};
pub use weave::{Shape, Woven};
use weave::Weave;

/// 頂点の配列の積み場の深さ (GL_MAX_CLIENT_ATTRIB_STACK_DEPTH)。
pub const CLIENT_DEPTH: usize = 16;
/// 積むものを選ぶビット: 画像の並び (GL_CLIENT_PIXEL_STORE_BIT)。
const PIXEL_STORE_BIT: u32 = 1;
/// 積むものを選ぶビット: 頂点の配列 (GL_CLIENT_VERTEX_ARRAY_BIT)。
const VERTEX_ARRAY_BIT: u32 = 2;

/// 一つの配列の、ゲストのメモリの並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Track {
    /// 一つの要素の成分の数。
    pub size: i32,
    /// 成分の型。
    pub kind: Kind,
    /// 要素の間のバイトの数。0 は詰めた並び。
    pub stride: i32,
    /// 初めの要素の番地。
    pub at: u32,
    /// glEnableClientState で使うことにしたか。
    pub enabled: bool,
    /// 並びを置いたバッファの名前。0 はゲストのメモリで、他は [`Track::at`] がバッファの中の位置。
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

/// 六つの配列。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Arrays {
    /// 位置。
    vertex: Track,
    /// 法線。
    normal: Track,
    /// 色。
    color: Track,
    /// 色の番号。
    index: Track,
    /// テクスチャの座標。
    coords: [Track; UNITS],
    /// 縁。
    edge: Track,
    /// 束ねたバッファ。
    pub bound: Bindings,
    /// テクスチャの座標の配列の呼び出しが向く単位 (glClientActiveTexture)。
    pub unit: usize,
    /// 汎用の属性の配列。
    attributes: [Attribute; attribute::ATTRIBUTES],
}



/// 要素の呼び出しの順。位置は最後。
const ORDER: [Array; 6] = [Array::Edge, Array::Coord, Array::Color, Array::Index, Array::Normal, Array::Vertex];

impl Arrays {
    /// 文脈を作ったときの配列。
    pub const START: Arrays = Arrays { vertex: Array::Vertex.start(), normal: Array::Normal.start(), color: Array::Color.start(), index: Array::Index.start(), coords: [Array::Coord.start(); UNITS], edge: Array::Edge.start(), bound: Bindings { array: 0, element: 0 }, unit: 0, attributes: [Attribute::START; attribute::ATTRIBUTES] };

    /// 配列 `array`。
    ///
    /// # 契約
    /// - 後: 覚えている並び @test(pointers_are_checked_in_order)
    #[must_use]
    pub fn get(&self, array: Array) -> &Track {
        match array {
            Array::Vertex => &self.vertex,
            Array::Normal => &self.normal,
            Array::Color => &self.color,
            Array::Index => &self.index,
            // `unit` は [`Arrays::point_unit`] が並びの中に止める。
            Array::Coord => {
                let [first, ..] = &self.coords;
                self.coords.get(self.unit).absent(Absent::PastEnd, first)
            }
            Array::Edge => &self.edge,
        }
    }

    /// 書き換える配列 `array`。
    ///
    /// # 契約
    /// - 後: [`Arrays::get`] と同じ並び @test(pointers_are_checked_in_order)
    fn track(&mut self, array: Array) -> &mut Track {
        match array {
            Array::Vertex => &mut self.vertex,
            Array::Normal => &mut self.normal,
            Array::Color => &mut self.color,
            Array::Index => &mut self.index,
            Array::Coord => {
                let [first, rest @ ..] = &mut self.coords;
                match self.unit.checked_sub(1).and_then(|at| rest.get_mut(at)) {
                    Some(track) => track,
                    None => first,
                }
            }
            Array::Edge => &mut self.edge,
        }
    }

    /// 配列の番地 `name` (glGetPointerv)。
    ///
    /// # 契約
    /// - 後: 最後に渡された番地 @test(pointers_are_checked_in_order)
    #[must_use]
    #[flux_rs::spec(fn(&Self, PlaceName) -> u32)]
    pub fn place(&self, name: PlaceName) -> u32 {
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
        self.unit = coordinate_unit(word).ok_or(GlError::InvalidEnum)?;
        Ok(())
    }

    /// 配列 `array` を使うかを `enabled` にする (glEnableClientState)。
    ///
    /// # 契約
    /// - 後: その配列だけが変わる @test(woven_arrays_follow_their_form)
    pub fn enable(&mut self, array: Array, enabled: bool) {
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
        for track in self.coords.iter_mut().chain(self.attributes.iter_mut().map(|attribute| &mut attribute.track)) {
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
            if array == Array::Vertex {
                for index in 1..MOST_ATTRIBUTES {
                    made.extend(self.attribute_element(index, element, read)?);
                }
                // 番号 0 の属性の配列は、位置の配列の代わりに頂点を渡す。
                if let Some(position) = self.attribute_element(0, element, read)? {
                    made.push(position);
                    continue;
                }
            }
            // テクスチャの座標は、向いている単位によらず全ての単位を読む。
            let tracks: [Option<(&Track, u32)>; UNITS] = match array {
                Array::Coord => core::array::from_fn(|unit| self.coords.get(unit).zip(u32::try_from(unit).ok())),
                Array::Vertex | Array::Normal | Array::Color | Array::Index | Array::Edge => core::array::from_fn(|unit| (unit == 0).then(|| (self.get(array), 0))),
            };
            for (track, unit) in tracks.into_iter().flatten() {
                if !track.enabled {
                    continue;
                }
                let mut bytes = [0; 32];
                let (part, _) = bytes.split_at_mut_checked(crate::number::index(track.len())).absent_default(Absent::OutOfRange);
                read(Source { buffer: track.buffer, at: track.place(element) }, part)?;
                let command = array.command(track.kind, part);
                made.push(if let Command::TexCoord(coords) = command && unit != 0 { Command::MultiTexCoord(TEXTURE0.saturating_add(unit), coords) } else { command });
            }
        }
        Ok(())
    }
}

mod client;

pub(crate) use client::Saved;

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
