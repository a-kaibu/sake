//! 状態の組ごとの答え。

use super::*;
use crate::state::unit_coords;
use crate::framebuffer::{COLOR, Way};
use crate::framebuffer::renderbuffer::MOST_SIDE;
use crate::framebuffer::samples::MOST_SAMPLES;

impl Context {
    /// 頂点と行列と光の値。
    ///
    /// # 契約
    /// - 拒む: この組の名前でなければ `None`
    /// - 後: 名前の今の値 @test(the_first_values_are_the_measured_ones) @test(changed_values_are_read_back)
    pub(super) fn of_vertices(&self, name: u32) -> Option<Vec<Value>> {
        let groups = &self.groups;
        let [front, back] = groups.polygon.modes;
        let (tracked_face, tracked) = groups.lighting.tracking;
        let one = |value: Value| vec![value];
        Some(match name {
            0xb00 => each(groups.current.color, Value::Color),
            0xb01 => one(Value::Float(groups.current.index)),
            0xb02 => each(groups.current.normal, Value::Color),
            0xb03 => each(groups.current.coords.get(crate::number::index(groups.units.active)).copied()?, Value::Float),
            0x84e0 => one(word(TEXTURE0.saturating_add(groups.units.active))),
            0x84e1 => one(word(TEXTURE0.saturating_add(u32::try_from(self.arrays.unit).ok()?))),
            0x84e2 => one(count(UNITS)),
            // GL_MAX_CLIP_PLANES。
            0xd32 => one(count(groups.clip_planes())),
            // GL_MAX_TEXTURE_COORDS と GL_MAX_TEXTURE_IMAGE_UNITS、頂点の段のものと全ての段を合わせたもの。
            0x8871 if groups.exact => one(count(UNITS)),
            0x8872 | 0x8b4c if groups.exact => one(word(32)),
            // GL_MAX_DRAW_BUFFERS、頂点と画素の段の定数の数と、段の間の値の数。
            0x8824 if groups.exact => one(word(8)),
            0x8b49 if groups.exact => one(word(16380)),
            0x8b4a if groups.exact => one(word(16352)),
            0x8b4b if groups.exact => one(word(124)),
            0x8b4d if groups.exact => one(word(IMAGE_UNITS)),
            0x8869 => one(word(crate::state::MOST_ATTRIBUTES)),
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
    pub(super) fn of_raster(&self, name: u32, height: u32) -> Option<Vec<Value>> {
        let raster = &self.groups.current.raster;
        let [index, ..] = raster.color;
        Some(match (name, self.format.kind) {
            (0xb04, Kind::Index) => each([1.0; 4], Value::Float),
            (0xb04, Kind::Rgb | Kind::Rgba) => each(raster.color, Value::Color),
            (0xb05, Kind::Index) => vec![Value::Float(index)],
            (0xb05, Kind::Rgb | Kind::Rgba) => vec![Value::Float(1.0)],
            (0xb06, _) => each(unit_coords(&raster.coords, crate::number::index(self.groups.units.active)), Value::Float),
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
    pub(super) fn of_fragments(&self, name: u32) -> Option<Vec<Value>> {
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
            0x84e8 => one(word(MOST_SIDE)),
            // ウィンドウの面の GL_SAMPLE_BUFFERS と GL_SAMPLES、GL_MAX_SAMPLES。
            0x80a8 | 0x80a9 if groups.exact => one(word(0)),
            0x8d57 if groups.exact => one(word(MOST_SAMPLES)),
            0x821d => one(count(DRIVER_EXTENSIONS.split(' ').count())),
            0x8b8d => one(word(self.program)),
            0x8ca6 => one(word(self.framebuffers.bound(Way::Draw))),
            0x8caa => one(word(self.framebuffers.bound(Way::Read))),
            0x8ca7 => one(word(self.framebuffers.renderbuffer)),
            0x8cdf => one(word(1)),
            0xc01 => one(word(match self.framebuffers.current(Way::Draw) {
                Some(held) => attachment(held.draws),
                None => groups.color.draw.word(),
            })),
            0xc02 => one(word(match self.framebuffers.current(Way::Read) {
                Some(held) => attachment(held.reads),
                None => groups.read.word(),
            })),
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
    pub(super) fn of_transfer(&self, name: u32) -> Option<Vec<Value>> {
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
}

/// フレームバッファーの描く面か読む面の語。選んでいれば GL_COLOR_ATTACHMENT0、他は GL_NONE。
const fn attachment(chosen: bool) -> u32 {
    if chosen { COLOR } else { 0 }
}
