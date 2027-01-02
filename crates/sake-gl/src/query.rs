//! 文脈の値を読む呼び出し (glGet・glIsEnabled・glGetLight・glGetMaterial)。
//! 値と型は kikizake の opengl の defaults-*・set-values-* の goldens (Windows 実機) と guest/glstate.golden。

use sake_num::{Absent, OrAbsent};

use crate::buffer::Target;
use crate::array::{Array, CLIENT_DEPTH};
use crate::list::{Draft, NESTING};
use crate::command::LightVector;
use crate::context::{ATTRIB_DEPTH, Context, MODELVIEW_DEPTH, OTHER_DEPTH};
use crate::enable::Cap;
use crate::error::GlError;
use crate::format::{Buffers, Format, Kind};
use crate::light::{LIGHTS, LightScalar, MaterialColor, Scales};
use crate::maps::MapName;
use crate::matrix::Matrix;
use crate::names::{Face, HintTarget};
use crate::number::narrow;
use crate::pixel::Store;
use crate::state::{Area, IMAGE_UNITS, MAX_VIEWPORT, TEXTURE0, UNITS};
use crate::value::Value;

pub mod calls;
mod values;
mod state_values;

use values::{area, at_start, bits, count, each, limit, matrix, of_format, of_store, word};

/// 状態の答えに出る、描く先の面の様子 (`Frame::look`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// 高さ。
    pub height: u32,
    /// 赤・緑・青のビット数。
    pub bits: [u8; 3],
}

/// 値を尋ねる所。同じ基本の型の二つの語を、順で取り違えないように名前で受ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask {
    /// 何の値か (テクスチャの先、座標、光、面の語)。
    pub of: u32,
    /// どの値か。
    pub name: u32,
}

impl Context {
    /// リストの値。
    ///
    /// # 契約
    /// - 拒む: リストの名前でなければ `None`
    /// - 後: 作っているリストの作り方と名前 (無ければ 0)、名前の基 @test(changed_values_are_read_back) @test(sake::guests gllist::the_default_host_matches_windows)
    fn of_lists(&self, name: u32) -> Option<Vec<Value>> {
        let of_draft = |part: fn(&Draft) -> u32| self.draft.as_ref().map(part).absent(Absent::Unset, 0);
        Some(vec![word(match name {
            // GL_LIST_MODE・GL_LIST_BASE・GL_LIST_INDEX
            0xb30 => self.list_mode,
            0xb32 => self.groups.list_base,
            0xb33 => of_draft(|draft| draft.name),
            _ => return None,
        })])
    }

    /// 選択の値。
    ///
    /// # 契約
    /// - 拒む: 選択の名前でなく、決まらない名前の数なら `None`
    /// - 後: 描き方、名前の数、バッファの語の数 @test(sake::guests glselect::the_default_host_matches_windows)
    fn of_selection(&self, name: u32) -> Option<Vec<Value>> {
        Some(vec![match name {
            // GL_RENDER_MODE
            0xc40 => word(self.selection.mode()),
            // GL_FEEDBACK_BUFFER_SIZE・GL_FEEDBACK_BUFFER_TYPE。渡していなければ 0。
            0xdf1 => count(self.selection.returned().map(|returned| returned.buffer.size).absent(Absent::Unset, 0)),
            0xdf2 => word(self.selection.returned().map(|returned| returned.layout.word()).absent(Absent::Unset, 0)),
            // GL_NAME_STACK_DEPTH
            0xd70 => count(self.selection.depth()?),
            // GL_SELECTION_BUFFER_SIZE
            0xdf4 => count(self.selection.buffer().size),
            _ => return None,
        }])
    }

    /// 頂点の配列の値。
    ///
    /// # 契約
    /// - 拒む: 頂点の配列の名前でなければ `None`
    /// - 後: 配列の成分の数、型、間と、積んだ数 @test(changed_values_are_read_back) @test(sake::guests glarray::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, u32) -> Option<Vec<Value>>)]
    fn of_arrays(&self, name: u32) -> Option<Vec<Value>> {
        let size = |array| Value::Int(self.arrays.get(array).size);
        let kind = |array| word(self.arrays.get(array).kind.word());
        let stride = |array| Value::Int(self.arrays.get(array).stride);
        Some(vec![match name {
            // GL_CLIENT_ATTRIB_STACK_DEPTH
            0xbb1 => count(self.client.len()),
            0x807a => size(Array::Vertex),
            0x807b => kind(Array::Vertex),
            0x807c => stride(Array::Vertex),
            0x807e => kind(Array::Normal),
            0x807f => stride(Array::Normal),
            0x8081 => size(Array::Color),
            0x8082 => kind(Array::Color),
            0x8083 => stride(Array::Color),
            0x8085 => kind(Array::Index),
            0x8086 => stride(Array::Index),
            0x8088 => size(Array::Coord),
            0x8089 => kind(Array::Coord),
            0x808a => stride(Array::Coord),
            0x808c => stride(Array::Edge),
            // GL_ARRAY_BUFFER_BINDING と GL_ELEMENT_ARRAY_BUFFER_BINDING
            0x8894 => word(self.arrays.bound.get(Target::Array)),
            0x8895 => word(self.arrays.bound.get(Target::Element)),
            // 並びごとのバッファ (GL_VERTEX_ARRAY_BUFFER_BINDING から GL_EDGE_FLAG_ARRAY_BUFFER_BINDING)
            0x8896 => word(self.arrays.get(Array::Vertex).buffer),
            0x8897 => word(self.arrays.get(Array::Normal).buffer),
            0x8898 => word(self.arrays.get(Array::Color).buffer),
            0x8899 => word(self.arrays.get(Array::Index).buffer),
            0x889a => word(self.arrays.get(Array::Coord).buffer),
            0x889b => word(self.arrays.get(Array::Edge).buffer),
            _ => return None,
        }])
    }

    /// glGet の値。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間は [`GlError::InvalidOperation`]、知らない名前は [`GlError::InvalidEnum`] @test(reading_fails_as_measured)
    /// - 後: 名前の今の値 (数と型は名前で決まる) @test(the_first_values_are_the_measured_ones) @test(changed_values_are_read_back)
    pub fn get(&self, name: u32, look: Look) -> Result<Vec<Value>, GlError> {
        self.outside()?;
        if let Some(cap) = Cap::offered(name, self.groups.exact) {
            return Ok(vec![Value::Bool(self.groups.enables.has(cap))]);
        }
        if let Some(array) = Array::new(name) {
            return Ok(vec![Value::Bool(self.arrays.get(array).enabled)]);
        }
        // 固定機能の状態を持たない単位では、今の座標とテクスチャの行列は聞けない。
        if !self.has_fixed_unit() && matches!(name, 0xb03 | 0xb06 | 0xba5 | 0xba8) {
            return Err(GlError::InvalidOperation);
        }
        limit(name)
            .or_else(|| of_format(self.format, look.bits, name))
            .or_else(|| at_start(name))
            .or_else(|| self.of_selection(name))
            .or_else(|| of_store(&self.unpack, name.checked_sub(0xcf0)?))
            .or_else(|| of_store(&self.pack, name.checked_sub(0xd00)?))
            .or_else(|| self.of_names(name))
            .or_else(|| self.of_vertices(name))
            .or_else(|| self.of_lists(name))
            .or_else(|| self.of_arrays(name))
            .or_else(|| self.of_raster(name, look.height))
            .or_else(|| self.of_fragments(name))
            .or_else(|| self.of_transfer(name))
            .ok_or(GlError::InvalidEnum)
    }

    /// 今のテクスチャの名前 (GL_TEXTURE_BINDING_1D・GL_TEXTURE_BINDING_2D)。
    ///
    /// # 契約
    /// - 拒む: この組の名前でなければ `None`
    /// - 後: 今の名前 @test(sake-gl texture::tests::names_are_bound_to_one_target) @test(sake::guests gltexname::the_default_host_matches_windows)
    pub(crate) fn of_names(&self, name: u32) -> Option<Vec<Value>> {
        let held = match name {
            0x8068 => self.textures.held.line,
            0x8069 => self.textures.held.plane,
            _ => return None,
        };
        Some(vec![Value::Int(held.name.cast_signed())])
    }

    /// 機能が入っているか (glIsEnabled)。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間は [`GlError::InvalidOperation`]、機能でない語は [`GlError::InvalidEnum`] @test(reading_fails_as_measured)
    /// - 後: 入っていれば真 @test(changed_values_are_read_back)
    pub fn enabled(&self, cap: u32) -> Result<bool, GlError> {
        self.outside()?;
        if let Some(array) = Array::new(cap) {
            return Ok(self.arrays.get(array).enabled);
        }
        Ok(self.groups.enables.has(Cap::offered(cap, self.groups.exact).ok_or(GlError::InvalidEnum)?))
    }

    /// 光の値 (glGetLight)。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間は [`GlError::InvalidOperation`]、光か名前でない語は [`GlError::InvalidEnum`] @test(reading_fails_as_measured)
    /// - 後: 目の座標の位置と向き、色、数。整数では色だけを広げる @test(lights_and_materials_are_read_back)
    pub fn light(&self, Ask { of: light, name }: Ask) -> Result<Vec<Value>, GlError> {
        self.outside()?;
        let (_, light) = self.groups.lighting.numbered(light).ok_or(GlError::InvalidEnum)?;
        let scales = Scales::new(self.format);
        Ok(match LightVector::new(name) {
            Some(LightVector::Ambient) => each(light.ambient.shown(scales), Value::Color),
            Some(LightVector::Diffuse) => each(light.diffuse.shown(scales), Value::Color),
            Some(LightVector::Specular) => each(light.specular.shown(scales), Value::Color),
            Some(LightVector::Position) => each(light.position, Value::Float),
            Some(LightVector::SpotDirection) => each(light.direction, Value::Float),
            None => vec![Value::Float(light.get(LightScalar::new(name).ok_or(GlError::InvalidEnum)?))],
        })
    }

    /// 材質の値 (glGetMaterial)。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間は [`GlError::InvalidOperation`]、表か裏でない面と名前でない語は [`GlError::InvalidEnum`] @test(reading_fails_as_measured)
    /// - 後: その面の値。整数では色だけを広げる @test(lights_and_materials_are_read_back)
    pub fn material(&self, Ask { of: face, name }: Ask) -> Result<Vec<Value>, GlError> {
        self.outside()?;
        let [front, back] = &self.groups.lighting.materials;
        let material = match Face::new(face) {
            Some(Face::Front) => front,
            Some(Face::Back) => back,
            Some(Face::FrontAndBack) | None => return Err(GlError::InvalidEnum),
        };
        let color = |which| Ok(each(material.color(which, Scales::new(self.format)), Value::Color));
        match name {
            0x1200 => color(MaterialColor::Ambient),
            0x1201 => color(MaterialColor::Diffuse),
            0x1202 => color(MaterialColor::Specular),
            0x1600 => color(MaterialColor::Emission),
            0x1601 => Ok(vec![Value::Float(material.shininess.get())]),
            0x1603 => Ok(each(material.indexes, Value::Float)),
            _ => Err(GlError::InvalidEnum),
        }
    }
}

impl Context {
    /// 切り取る面の式 (glGetClipPlane)。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間は [`GlError::InvalidOperation`]、面でない語は [`GlError::InvalidEnum`] @test(reading_fails_as_measured)
    /// - 後: 目の座標の式の四つの係数 @test(planes_are_read_in_eye_space)
    pub fn plane(&self, plane: u32) -> Result<Vec<Value>, GlError> {
        self.outside()?;
        let offered = self.groups.planes.get(..self.groups.clip_planes());
        let slot = plane.checked_sub(Cap::ClipPlane0.word()).and_then(|index| offered?.get(usize::try_from(index).ok()?));
        slot.map(|equation| each(*equation, Value::Float)).ok_or(GlError::InvalidEnum)
    }

    /// 実装の文字列 (glGetString)。
    ///
    /// # 契約
    /// - 拒む: 知らない名前は [`GlError::InvalidEnum`] @test(reading_fails_as_measured)
    /// - 後: 名前の文字列。glBegin と glEnd の間でも答える @test(reading_fails_as_measured)
    pub fn text(name: u32) -> Result<GlString, GlError> {
        GlString::new(name).ok_or(GlError::InvalidEnum)
    }
}

mod string;

pub use string::{DRIVER_EXTENSIONS, GlString};

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
