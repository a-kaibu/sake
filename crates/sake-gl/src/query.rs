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
use crate::format::{Buffers, Format, Kind, STENCIL_BITS};
use crate::light::{LIGHTS, LightScalar, MaterialColor, Scales};
use crate::maps::MapName;
use crate::matrix::Matrix;
use crate::names::{Face, HintTarget, gl_enum};
use crate::number::narrow;
use crate::pixel::Store;
use crate::state::{Area, MAX_VIEWPORT, TEXTURE0, UNITS};
use crate::value::Value;

/// 状態の答えに出る、描く先の面の様子 (`Frame::look`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// 高さ。
    pub height: u32,
    /// 赤・緑・青のビット数。
    pub bits: [u8; 3],
}

/// 数 `value` (積み場の深さと限り) の整数の値。
///
/// # 契約
/// - 後: 下の 32 ビット @test(the_first_values_are_the_measured_ones)
const fn count(value: usize) -> Value {
    let [a, b, c, d, ..] = value.to_le_bytes();
    Value::Int(i32::from_le_bytes([a, b, c, d]))
}

/// 語 `value` の整数の値 (glGetIntegerv は符号付きで返す)。
///
/// # 契約
/// - 後: 同じ 32 ビット @test(the_first_values_are_the_measured_ones)
const fn word(value: u32) -> Value {
    Value::Int(value.cast_signed())
}

/// ビット数の値。
///
/// # 契約
/// - 後: 同じ数 @test(the_first_values_are_the_measured_ones)
fn bits(value: u8) -> Value {
    Value::Int(i32::from(value))
}

/// 範囲の四つの値。
///
/// # 契約
/// - 後: 左、下、幅、高さ @test(changed_values_are_read_back)
fn area(area: Area) -> Vec<Value> {
    vec![Value::Int(area.x), Value::Int(area.y), word(area.width), word(area.height)]
}

/// 行列の十六の値 (列の順)。
///
/// # 契約
/// - 後: 列ごとに上から @test(changed_values_are_read_back)
fn matrix(matrix: &Matrix) -> Vec<Value> {
    matrix.0.iter().flat_map(|column| column.map(Value::Float)).collect()
}

/// 並びの全てを `kind` の値にする。
///
/// # 契約
/// - 後: 同じ順の値 @test(changed_values_are_read_back)
fn each<const N: usize>(values: [f32; N], kind: fn(f32) -> Value) -> Vec<Value> {
    values.into_iter().map(kind).collect()
}

/// 実装の限りの値 (どの文脈でも同じ)。
///
/// # 契約
/// - 拒む: 限りの名前でなければ `None`
/// - 後: 測った値 @test(the_first_values_are_the_measured_ones)
fn limit(name: u32) -> Option<Vec<Value>> {
    Some(match name {
        // GL_POINT_SIZE_RANGE・GL_LINE_WIDTH_RANGE と、その刻み。
        0xb12 | 0xb22 => vec![Value::Float(0.5), Value::Float(10.0)],
        0xb13 | 0xb23 => vec![Value::Float(0.125)],
        // GL_MAX_LIST_NESTING
        0xb31 => vec![word(NESTING)],
        // GL_MAX_EVAL_ORDER
        0xd30 => vec![Value::Int(30)],
        0xd31 => vec![count(LIGHTS)],
        // GL_MAX_CLIP_PLANES
        0xd32 => vec![Value::Int(6)],
        // GL_MAX_TEXTURE_SIZE
        0xd33 => vec![Value::Int(1024)],
        // GL_MAX_PIXEL_MAP_TABLE
        0xd34 => vec![Value::Int(65536)],
        // GL_MAX_ATTRIB_STACK_DEPTH
        0xd35 => vec![count(ATTRIB_DEPTH)],
        // GL_MAX_CLIENT_ATTRIB_STACK_DEPTH
        0xd3b => vec![count(CLIENT_DEPTH)],
        0xd36 => vec![count(MODELVIEW_DEPTH)],
        // GL_MAX_NAME_STACK_DEPTH
        0xd37 => vec![Value::Int(128)],
        0xd38 | 0xd39 => vec![count(OTHER_DEPTH)],
        0xd3a => vec![word(MAX_VIEWPORT); 2],
        // GL_SUBPIXEL_BITS
        0xd50 => vec![Value::Int(3)],
        _ => return None,
    })
}

/// 文脈を作ったときの値のまま変わらない値: 選択と折り返し、評価器の格子。変える関数を [`crate::command::Command`] に足すときに、文脈の欄に移す。
///
/// # 契約
/// - 拒む: この組の名前でなければ `None`
/// - 後: 測った初めの値 @test(the_first_values_are_the_measured_ones) @test(sake::guests glstate::the_default_host_matches_windows)
fn at_start(name: u32) -> Option<Vec<Value>> {
    Some(match name {
        // GL_NAME_STACK_DEPTH・GL_FEEDBACK_BUFFER_SIZE・GL_FEEDBACK_BUFFER_TYPE・GL_SELECTION_BUFFER_SIZE
        0xd70 | 0xdf1 | 0xdf2 | 0xdf4 => vec![Value::Int(0)],
        // GL_RENDER_MODE は GL_RENDER。
        0xc40 => vec![Value::Int(0x1c00)],
        // GL_MAP1_GRID_SEGMENTS
        0xdd1 => vec![Value::Int(1)],
        // GL_MAP1_GRID_DOMAIN・GL_MAP2_GRID_DOMAIN・GL_MAP2_GRID_SEGMENTS
        0xdd0 => each([0.0, 1.0], Value::Float),
        0xdd2 => each([0.0, 1.0, 0.0, 1.0], Value::Float),
        0xdd3 => vec![Value::Int(1); 2],
        // GL_MAX_ELEMENTS_VERTICES_WIN・GL_MAX_ELEMENTS_INDICES_WIN
        0x80e8 => vec![Value::Int(256)],
        0x80e9 => vec![Value::Int(2048)],
        _ => return None,
    })
}

/// 画素の形式で決まる値。
///
/// # 契約
/// - 拒む: 形式の名前でなければ `None`
/// - 後: 形式の値 @test(the_first_values_are_the_measured_ones)
fn of_format(format: Format, [red, green, blue]: [u8; 3], name: u32) -> Option<Vec<Value>> {
    let indexed = matches!(format.kind, Kind::Index);
    let (_, [accum_red, accum_green, accum_blue, accum_alpha]) = format.accum();
    Some(vec![match name {
        // GL_INDEX_MODE・GL_RGBA_MODE・GL_DOUBLEBUFFER・GL_STEREO
        0xc30 => Value::Bool(indexed),
        0xc31 => Value::Bool(!indexed),
        0xc32 => Value::Bool(matches!(format.buffers, Buffers::Double)),
        0xc33 => Value::Bool(false),
        // GL_AUX_BUFFERS
        0xc00 => Value::Int(0),
        0xd51 => bits(format.index_bits()),
        0xd52 => bits(red),
        0xd53 => bits(green),
        0xd54 => bits(blue),
        0xd55 => bits(format.alpha_bits()),
        0xd56 => bits(format.depth.bits()),
        0xd57 => bits(STENCIL_BITS),
        0xd58 => bits(accum_red),
        0xd59 => bits(accum_green),
        0xd5a => bits(accum_blue),
        0xd5b => bits(accum_alpha),
        _ => return None,
    }])
}

/// 画像の並びの値。`at` は GL_UNPACK_SWAP_BYTES・GL_PACK_SWAP_BYTES からの番号。
///
/// # 契約
/// - 拒む: 番号が 6 以上なら `None`
/// - 後: glPixelStore で入れた値 @test(changed_values_are_read_back)
fn of_store(store: &Store, at: u32) -> Option<Vec<Value>> {
    Some(vec![match at {
        0 => Value::Bool(store.swap),
        1 => Value::Bool(store.lsb_first),
        2 => word(store.row_length),
        3 => word(store.skip_rows),
        4 => word(store.skip_pixels),
        5 => word(store.alignment.bytes()),
        _ => return None,
    }])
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
        if let Some(cap) = Cap::new(name) {
            return Ok(vec![Value::Bool(self.groups.enables.has(cap))]);
        }
        if let Some(array) = Array::new(name) {
            return Ok(vec![Value::Bool(self.arrays.get(array).enabled)]);
        }
        limit(name)
            .or_else(|| of_format(self.format, look.bits, name))
            .or_else(|| at_start(name))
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

    /// 頂点と行列と光の値。
    ///
    /// # 契約
    /// - 拒む: この組の名前でなければ `None`
    /// - 後: 名前の今の値 @test(the_first_values_are_the_measured_ones) @test(changed_values_are_read_back)
    fn of_vertices(&self, name: u32) -> Option<Vec<Value>> {
        let groups = &self.groups;
        let [front, back] = groups.polygon.modes;
        let (tracked_face, tracked) = groups.lighting.tracking;
        let one = |value: Value| vec![value];
        Some(match name {
            0xb00 => each(groups.current.color, Value::Color),
            0xb01 => one(Value::Float(groups.current.index)),
            0xb02 => each(groups.current.normal, Value::Color),
            0xb03 => each(if groups.other.active == 0 { groups.current.coords } else { groups.current.second }, Value::Float),
            0x84e0 => one(word(TEXTURE0.saturating_add(groups.other.active))),
            0x84e1 => one(word(TEXTURE0.saturating_add(self.arrays.unit))),
            0x84e2 => one(word(UNITS)),
            0xb11 => one(Value::Float(groups.point_size)),
            0xb21 => one(Value::Float(groups.line.width)),
            0xb25 => one(word(u32::from(groups.line.pattern))),
            0xb26 => one(bits(groups.line.factor)),
            0xb40 => vec![word(front.word()), word(back.word())],
            0xb43 => one(bits(groups.current.edge)),
            0xb45 => one(word(groups.polygon.cull.word())),
            0xb46 => one(word(groups.polygon.front.word())),
            0xb51 => one(Value::Bool(groups.lighting.local_viewer)),
            0xb52 => one(Value::Bool(groups.lighting.two_sided)),
            0xb53 => each(groups.lighting.scene.shown(Scales::new(self.format)), Value::Color),
            0xb54 => one(word(groups.shade.word())),
            0xb55 => one(word(tracked_face.word())),
            0xb56 => one(word(tracked.word())),
            0xb70 => each(groups.viewport.depth, Value::Color),
            0xba0 => one(word(groups.matrix.word())),
            0xba2 => area(groups.viewport.area),
            0xba3 => one(count(self.matrices.modelview.depth())),
            0xba4 => one(count(self.matrices.projection.depth())),
            0xba5 => one(count(self.matrices.texture.depth())),
            0xba6 => matrix(&self.matrices.modelview.top()),
            0xba7 => matrix(&self.matrices.projection.top()),
            0xba8 => matrix(&self.matrices.texture.top()),
            0xbb0 => one(count(self.attribute_depth())),
            0x2a00 => one(Value::Float(groups.polygon.offset_units)),
            0x8038 => one(Value::Float(groups.polygon.offset_factor)),
            _ => return None,
        })
    }

    /// ラスタの位置の値と、画素の表の大きさ。
    ///
    /// # 契約
    /// - 拒む: この組の名前でなければ `None`
    /// - 後: 名前の今の値。色は、色の番号の形式では整数に広げない 1、番号は色の番号の形式でなければ 1 @test(the_first_values_are_the_measured_ones) @test(the_raster_position_is_read_back)
    fn of_raster(&self, name: u32, height: u32) -> Option<Vec<Value>> {
        let raster = &self.groups.current.raster;
        let [index, ..] = raster.color;
        Some(match (name, self.format.kind) {
            (0xb04, Kind::Index) => each([1.0; 4], Value::Float),
            (0xb04, Kind::Rgb | Kind::Rgba) => each(raster.color, Value::Color),
            (0xb05, Kind::Index) => vec![Value::Float(index)],
            (0xb05, Kind::Rgb | Kind::Rgba) => vec![Value::Float(1.0)],
            (0xb06, _) => each(if self.groups.other.active == 0 { raster.coords } else { raster.second }, Value::Float),
            (0xb07, _) => each(raster.shown(height), Value::Float),
            (0xb08, _) => vec![Value::Bool(raster.valid)],
            (0xb09, _) => vec![Value::Float(raster.eye)],
            // GL_PIXEL_MAP_I_TO_I_SIZE から、表の名前と同じ順。
            _ => vec![count(self.maps.size(MapName::new(name.checked_sub(0x40)?)?))],
        })
    }

    /// 面と、面に書く前の比べの値。
    ///
    /// # 契約
    /// - 拒む: この組の名前でなければ `None`
    /// - 後: 名前の今の値。霧の色は成分の倍率を往復させた値 @test(the_first_values_are_the_measured_ones) @test(changed_values_are_read_back)
    fn of_fragments(&self, name: u32) -> Option<Vec<Value>> {
        let groups = &self.groups;
        let (source, dest) = groups.color.blend;
        // 色の描く側と面の側、アルファの描く側と面の側の係数。
        let [source_color, dest_color, source_alpha, dest_alpha] = match groups.color.modern.weights {
            Some(weights) => [weights.source.word(), weights.dest.word(), weights.source_alpha.word(), weights.dest_alpha.word()],
            None => [source.word(), dest.word(), source.word(), dest.word()],
        };
        let (alpha, reference) = groups.color.alpha;
        let [fail, depth_fail, pass] = groups.stencil.operations;
        let one = |value: Value| vec![value];
        Some(match name {
            0xb61 => one(Value::Float(groups.fog.index)),
            0xb62 => one(Value::Float(groups.fog.density)),
            0xb63 => one(Value::Float(groups.fog.start)),
            0xb64 => one(Value::Float(groups.fog.end)),
            0xb65 => one(word(groups.fog.mode.word())),
            0xb66 => each(Scales::drawn(self.format).round_trip(groups.fog.color), Value::Color),
            0xb72 => one(bits(groups.depth.write)),
            0xb73 => one(Value::Color(narrow(groups.depth.clear))),
            0xb74 => one(word(groups.depth.compare.word())),
            0xb80 => each(groups.clear_accum, Value::Color),
            0xb91 => one(bits(groups.stencil.clear)),
            0xb92 => one(word(groups.stencil.compare.word())),
            0xb93 => one(bits(groups.stencil.mask)),
            0xb94 => one(word(fail.word())),
            0xb95 => one(word(depth_fail.word())),
            0xb96 => one(word(pass.word())),
            0xb97 => one(bits(groups.stencil.reference)),
            0xb98 => one(bits(groups.stencil.write)),
            0xbc1 => one(word(alpha.word())),
            0xbc2 => one(Value::Float(reference)),
            0xbe0 | 0x80c8 => one(word(dest_color)),
            0xbe1 | 0x80c9 => one(word(source_color)),
            0x80ca => one(word(dest_alpha)),
            0x80cb => one(word(source_alpha)),
            0x8005 => each(groups.color.modern.tint, Value::Color),
            0x8009 => one(word(groups.color.modern.color.word())),
            0x883d => one(word(groups.color.modern.alpha.word())),
            0xbf0 => one(word(groups.color.logic.word())),
            0xc01 => one(word(groups.color.draw.word())),
            0xc02 => one(word(groups.read.word())),
            0xc10 => area(groups.scissor),
            0xc20 => one(Value::Float(groups.color.clear_index)),
            0xc21 => one(word(groups.color.index_mask)),
            0xc22 => each(groups.color.clear, Value::Color),
            0xc23 => groups.color.mask.map(bits).to_vec(),
            _ => one(word(groups.hints.get(HintTarget::new(name)?).word())),
        })
    }

    /// 画像の画素の変え方の値。
    ///
    /// # 契約
    /// - 拒む: この組の名前でなければ `None`
    /// - 後: 名前の今の値 @test(the_first_values_are_the_measured_ones) @test(changed_values_are_read_back)
    fn of_transfer(&self, name: u32) -> Option<Vec<Value>> {
        let transfer = &self.groups.transfer;
        let [red, green, blue, alpha] = transfer.color;
        let [zoom_x, zoom_y] = transfer.zoom;
        Some(vec![match name {
            0xd10 => Value::Bool(transfer.map_color),
            0xd11 => Value::Bool(transfer.map_stencil),
            0xd12 => Value::Int(transfer.index_shift),
            0xd13 => Value::Int(transfer.index_offset),
            0xd14 => Value::Float(red.scale),
            0xd15 => Value::Float(red.bias),
            0xd16 => Value::Float(zoom_x),
            0xd17 => Value::Float(zoom_y),
            0xd18 => Value::Float(green.scale),
            0xd19 => Value::Float(green.bias),
            0xd1a => Value::Float(blue.scale),
            0xd1b => Value::Float(blue.bias),
            0xd1c => Value::Float(alpha.scale),
            0xd1d => Value::Float(alpha.bias),
            0xd1e => Value::Float(transfer.depth.scale),
            0xd1f => Value::Float(transfer.depth.bias),
            _ => return None,
        }])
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
        Ok(self.groups.enables.has(Cap::new(cap).ok_or(GlError::InvalidEnum)?))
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
        let slot = plane.checked_sub(Cap::ClipPlane0.word()).and_then(|index| self.groups.planes.get(usize::try_from(index).ok()?));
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

gl_enum! {
    /// 実装の文字列の名前 (glGetString)。
    GlString {
        /// 作り手。
        Vendor = 0x1f00,
        /// 実装の名前。
        Renderer = 0x1f01,
        /// 版。
        Version = 0x1f02,
        /// 拡張。
        Extensions = 0x1f03,
    }
}

impl GlString {
    /// 文字列 (終わりの 0 は含まない)。
    ///
    /// # 契約
    /// - 後: 3D の装置の無い機械の opengl32 の文字列 @test(sake::guests glstate::the_default_host_matches_windows)
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            GlString::Vendor => "Microsoft Corporation",
            GlString::Renderer => "GDI Generic",
            GlString::Version => "1.1.0",
            GlString::Extensions => "GL_WIN_swap_hint GL_EXT_bgra GL_EXT_paletted_texture",
        }
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use sake_geom::Size;
    use crate::shared::Shared;
    use super::{GlString, Look};
    use crate::command::{Command, Given};
    use crate::context::Context;
    use crate::error::GlError;
    use crate::format::Number;
    use crate::maps::MapName;
    use crate::pixel::{Amount, StoreValue};
    use super::Ask;
    use crate::raster::Raster;
    use crate::value::Value;

    const LOOK: Look = Look { height: 121, bits: [8; 3] };

    fn context(format: u32) -> Context {
        Context::new(Number::new(format).unwrap().format(), Size { width: 184, height: 121 })
    }

    fn integers(context: &Context, name: u32) -> Vec<i32> {
        context.get(name, LOOK).unwrap().into_iter().map(Value::integer).collect()
    }

    #[test]
    fn the_raster_position_is_read_back() {
        for (number, color, index) in [(1, vec![Value::Color(0.5), Value::Color(0.25), Value::Color(1.0), Value::Color(0.0)], 1.0), (9, vec![Value::Float(1.0); 4], 0.5)] {
            let mut context = Context::new(Number::new(number).unwrap().format(), Size { width: 4, height: 4 });
            let mut raster = Raster::at([1.0, 2.0, 3.0], 4.0, 4);
            (raster.valid, raster.color, raster.eye) = (false, [0.5, 0.25, 1.0, 0.0], 5.0);
            context.groups.current.raster = raster;
            assert_eq!(context.get(0xb04, LOOK), Ok(color));
            assert_eq!(context.get(0xb05, LOOK), Ok(vec![Value::Float(index)]));
            assert_eq!(context.get(0xb07, Look { height: 3, ..LOOK }), Ok([1.0, 1.0, 3.0, 4.0].map(Value::Float).to_vec()));
            assert_eq!([context.get(0xb08, LOOK), context.get(0xb09, LOOK)], [Ok(vec![Value::Bool(false)]), Ok(vec![Value::Float(5.0)])]);
            context.maps.set(MapName::AlphaToAlpha, &[0.5f32; 3]);
            assert_eq!([context.get(0xcb0, LOOK), context.get(0xcb9, LOOK), context.get(0xcba, LOOK)], [Ok(vec![Value::Int(1)]), Ok(vec![Value::Int(3)]), Err(GlError::InvalidEnum)]);
        }
    }

    #[test]
    fn the_first_values_are_the_measured_ones() {
        let window = context(1);
        assert_eq!(integers(&window, 0xba2), [0, 0, 184, 121]);
        assert_eq!(integers(&window, 0xd3a), [16384, 16384]);
        assert_eq!([0xd31, 0xd35, 0xd36, 0xd38, 0xd50, 0xd51, 0xd52, 0xd55, 0xd57].map(|name| integers(&window, name)), [[8], [16], [32], [10], [3], [8], [8], [0], [8]]);
        assert_eq!(integers(&window, 0xb00), [2_147_482_496; 4]);
        assert_eq!([0xc30, 0xc31, 0xc32].map(|name| window.get(name, LOOK).unwrap()), [[Value::Bool(false)], [Value::Bool(true)], [Value::Bool(false)]]);
        assert_eq!(window.get(0xb71, LOOK).unwrap(), [Value::Bool(false)]);
    }

    #[test]
    fn changed_values_are_read_back() {
        let mut now = context(1);
        let start = now.clone();
        now.unpack.set(StoreValue::RowLength, Amount::integer(7)).unwrap();
        now.pack.set(StoreValue::Alignment, Amount::integer(1)).unwrap();
        now.groups.list_base = 9;
        now.new_list(crate::list::Asked { name: 6, making: 0x1301 }).unwrap();
        for (name, value) in [(0xb30, 0x1301), (0xb32, 9), (0xb33, 6)] {
            assert_eq!(now.get(name, LOOK), Ok(vec![Value::Int(value)]));
        }
        for command in [
            Command::Scissor([-1, 2, 3, 4]), Command::Hint(0xc54, 0x1102), Command::PolygonOffset([2.0, 3.0]), Command::PixelTransfer(0xd1c, 0.5), Command::PixelZoom([1.0, -1.0]), Command::BlendFunc(0x302, 0x303),
            Command::Enable(0xbe2, true), Command::Fog(0xb66, Given::Many([0.5; 4])), Command::MatrixMode(0x1701), Command::PushMatrix, Command::PushAttrib(1), Command::ColorMask([0, 5, 1, 0]),
        ] {
            now.apply(&mut Shared::default(), &command).unwrap();
        }
        let expected: [(u32, &[i32]); 14] = [
            (0xcf2, &[7]), (0xd05, &[1]), (0xcf5, &[4]), (0xc10, &[-1, 2, 3, 4]), (0xc54, &[0x1102]), (0x8038, &[2]), (0x2a00, &[3]), (0xd17, &[-1]), (0xbe0, &[0x303]), (0xbe1, &[0x302]), (0xba4, &[2]), (0xbb0, &[1]),
            (0xc23, &[0, 5, 1, 0]), (0xba0, &[0x1701]),
        ];
        for (name, values) in expected {
            assert_eq!(integers(&now, name), values, "{name:#x}");
        }
        assert_eq!((now.enabled(0xbe2), start.enabled(0xbe2)), (Ok(true), Ok(false)));
        assert_eq!(now.get(0xba7, LOOK).unwrap().len(), 16);
        let changed = (0xb00..0xe00).filter(|name| now.get(*name, LOOK) != start.get(*name, LOOK)).count();
        assert_eq!(changed, 17);
    }

    #[test]
    fn lights_and_materials_are_read_back() {
        let mut now = context(1);
        now.apply(&mut Shared::default(), &Command::Light(0x4002, 0x1203, Given::Many([1.0, 2.5, 3.0, 1.0]))).unwrap();
        assert_eq!(now.light(Ask { of: 0x4002, name: 0x1203 }).unwrap().into_iter().map(Value::integer).collect::<Vec<_>>(), [1, 3, 3, 1]);
        assert_eq!((0x1200..=0x1209).map(|name| now.light(Ask { of: 0x4000, name }).unwrap().len()).collect::<Vec<_>>(), [4, 4, 4, 4, 3, 1, 1, 1, 1, 1]);
        now.apply(&mut Shared::default(), &Command::Material(0x405, 0x1601, Given::One(9.0))).unwrap();
        assert_eq!([0x404, 0x405].map(|face| now.material(Ask { of: face, name: 0x1601 }).unwrap()), [[Value::Float(0.0)], [Value::Float(9.0)]]);
        assert_eq!([0x1200, 0x1201, 0x1202, 0x1600, 0x1603].map(|name| now.material(Ask { of: 0x404, name }).unwrap().len()), [4, 4, 4, 4, 3]);
    }

    #[test]
    fn planes_are_read_in_eye_space() {
        let mut now = context(1);
        now.apply(&mut Shared::default(), &Command::MultMatrix(crate::matrix::Matrix::translation(1.0, 2.0, 3.0))).unwrap();
        now.apply(&mut Shared::default(), &Command::ClipPlane(0x3001, [1.0, 0.0, 0.0, 5.0])).unwrap();
        assert_eq!(now.plane(0x3001).unwrap().into_iter().map(Value::double).collect::<Vec<_>>(), [1.0, 0.0, 0.0, 4.0]);
    }

    #[test]
    fn reading_fails_as_measured() {
        let mut now = context(1);
        assert_eq!([0, 0xaff, 0xe00].map(|name| now.get(name, LOOK)), [const { Err(GlError::InvalidEnum) }; 3]);
        assert_eq!([0x8073, 0x8074, 0x8079, 0x807a].map(|cap| now.enabled(cap)), [Err(GlError::InvalidEnum), Ok(false), Ok(false), Err(GlError::InvalidEnum)]);
        assert_eq!([now.light(Ask { of: 0x4008, name: 0x1200 }), now.light(Ask { of: 0x4000, name: 0x120a }), now.material(Ask { of: 0x408, name: 0x1200 }), now.material(Ask { of: 0x404, name: 0x1602 })], [const { Err(GlError::InvalidEnum) }; 4]);
        now.apply(&mut Shared::default(), &Command::Begin(0)).unwrap();
        assert_eq!([now.get(0xb00, LOOK), now.light(Ask { of: 0x4000, name: 0x1200 }), now.material(Ask { of: 0x404, name: 0x1200 })], [const { Err(GlError::InvalidOperation) }; 3]);
        assert_eq!(now.enabled(0xbd0), Err(GlError::InvalidOperation));
        assert_eq!((now.plane(0x3000), Context::text(0x1f00), now.ask_error()), (Err(GlError::InvalidOperation), Ok(GlString::Vendor), Some(GlError::InvalidOperation)));
        now.end().unwrap();
        assert_eq!((now.plane(0x3006), Context::text(0x1f04), now.ask_error(), now.ask_error()), (Err(GlError::InvalidEnum), Err(GlError::InvalidEnum), Some(GlError::InvalidOperation), None));
    }
}
