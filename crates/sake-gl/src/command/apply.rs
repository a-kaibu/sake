//! 呼び出しを行う。

use super::*;

impl Context {
    /// 呼び出し `command` を行う。誤りは記録する。
    ///
    /// # 契約
    /// - 後: [`Context::apply`] の通り。最初の誤りだけを覚える @test(unknown_words_change_nothing)
    pub fn run(&mut self, shared: &mut Shared, command: &Command) {
        if let Err(error) = self.apply(shared, command) {
            self.record(error);
        }
    }

    /// 呼び出し `command` を行う。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間で呼べないものは [`GlError::InvalidOperation`]、知らない語は [`GlError::InvalidEnum`]、範囲の外は [`GlError::InvalidValue`]、積み場の端は [`GlError::StackOverflow`] と [`GlError::StackUnderflow`]
    /// - 後: 呼び出しの変える状態だけが変わる @test(values_are_held_to_their_ranges) @test(vector_names_need_a_vector)
    /// - 失敗: 変えうる self, shared — [`Context::pop_attributes`] だけが変え、他の呼び出しは何も変えない @test(unknown_words_change_nothing) @test(sake-gl texture::tests::popped_attributes_bind_again)
    pub fn apply(&mut self, shared: &mut Shared, command: &Command) -> Result<(), GlError> {
        if !command.gives_vertices() {
            self.restore_color();
        }
        if self.drawing.is_some() && !command.inside() {
            return Err(GlError::InvalidOperation);
        }
        let fixed = self.has_fixed_unit();
        let groups = &mut self.groups;
        match *command {
            Command::Begin(primitive) => {
                self.drawing = Some(known(Primitive::new(primitive))?);
                self.batch = Batch { camera: self.camera(), vertices: Vec::new(), generics: Vec::new() };
                self.settle(shared);
            }
            Command::Vertex(place) => self.give(place),
            Command::VertexAttrib(index, value) => self.set_attribute(index, value)?,
            Command::Flush => {}
            Command::Name(op) => self.selection.name(op)?,
            Command::PassThrough(value) => {
                if let Some(feeding) = self.selection.feeding() {
                    feeding.token(crate::feedback::Token::Pass);
                    feeding.value(value);
                }
            }
            Command::Enable(cap, on) => {
                let cap = known(Cap::offered(cap, groups.exact))?;
                if !fixed && Enables::is_generator(cap) {
                    return Err(GlError::InvalidOperation);
                }
                if fixed || !Enables::is_per_unit(cap) {
                    groups.enables.switch(cap, on);
                }
                if cap == Cap::ColorMaterial {
                    self.track_color();
                }
            }
            Command::Hint(target, mode) => self.set_hint(target, mode)?,
            Command::MatrixMode(mode) => groups.matrix = known(MatrixMode::new(mode))?,
            Command::LoadIdentity => self.reset_matrix(),
            // 互換パックは今と同じ行列の読み込みを捨てる。
            Command::LoadMatrix(matrix) => {
                // 配列の比較は memcmp になって Kani の繰り返しの上限を超えるので、要素ごとに比べる。
                if !self.stack_top().0.as_flattened().iter().zip(matrix.0.as_flattened()).all(|(a, b)| a.to_bits() == b.to_bits()) {
                    self.step(|_| matrix);
                    self.forget_kinds();
                }
            }
            Command::MultMatrix(matrix) => {
                self.step(|top| top.times(&matrix));
                self.forget_kinds();
            }
            Command::Translate([x, y, z]) => {
                let exact = groups.exact;
                self.step(|top| if exact { top.translated_by_pack([x, y, z]) } else { top.times(&Matrix::translation(x, y, z)) });
                self.note_kinds(Made::TRANSLATION);
            }
            Command::Rotate(turn) => {
                let [degrees, x, y, z] = turn;
                let matrix = if groups.exact { Matrix::turned_by_pack(turn) } else { Some(Matrix::rotation(degrees, x, y, z)) };
                if let Some(matrix) = matrix {
                    self.step(|top| top.times(&matrix));
                    self.note_kinds(Made::ROTATION);
                }
            }
            Command::Scale([x, y, z]) => {
                self.step(|top| top.scaled(x, y, z));
                let even = (x - y).abs() < 1.0e-8 && (x - z).abs() < 1.0e-8;
                self.note_kinds(if even { Made::UNIFORM_SCALE } else { Made::GENERAL_SCALE });
            }
            Command::Ortho(planes) => {
                let matrix = if groups.exact { Matrix::ortho_of_pack(&planes)? } else { Matrix::ortho(&planes)? };
                self.step(|top| top.times(&matrix));
                self.note_kinds(Made::GENERAL_SCALE.with(Made::TRANSLATION));
            }
            Command::Frustum(planes) => {
                let matrix = if groups.exact { Matrix::frustum_of_pack(&planes)? } else { Matrix::frustum(&planes)? };
                self.step(|top| top.times(&matrix));
                self.note_kinds(Made::PERSPECTIVE);
            }
            Command::PushMatrix => self.push_matrix()?,
            Command::PopMatrix => self.pop_matrix()?,
            Command::Viewport([x, y, width, height]) => groups.viewport.area = Area::new(Point { x, y }, Size { width, height })?.held(),
            Command::Scissor([x, y, width, height]) => groups.scissor = Area::new(Point { x, y }, Size { width, height })?,
            Command::DepthRange(range) => groups.viewport.depth = range.map(|end| narrow(end.clamp(0.0, 1.0))),
            Command::CullFace(face) => groups.polygon.cull = known(Face::new(face))?,
            Command::FrontFace(winding) => groups.polygon.front = known(Winding::new(winding))?,
            Command::PolygonMode(face, mode) => {
                let (face, mode) = (known(Face::new(face))?, known(PolygonMode::new(mode))?);
                let [front, back] = groups.polygon.modes;
                groups.polygon.modes = match face {
                    Face::Front => [mode, back],
                    Face::Back => [front, mode],
                    Face::FrontAndBack => [mode, mode],
                };
            }
            Command::PolygonOffset([factor, units]) => {
                groups.polygon.offset_factor = factor;
                groups.polygon.offset_units = units;
            }
            Command::LineWidth(width) => groups.line.width = thick(width)?,
            Command::LineStipple(factor, pattern) => {
                groups.line.factor = held(factor.max(1));
                groups.line.pattern = pattern;
            }
            Command::PointSize(size) => groups.point_size = thick(size)?,
            Command::ShadeModel(shade) => groups.shade = known(Shade::new(shade))?,
            Command::AlphaFunc(compare, reference) => groups.color.alpha = (known(Compare::new(compare))?, unit(reference)),
            Command::BlendFunc(source, dest) => {
                groups.color.blend = (known(SourceFactor::new(source))?, known(DestFactor::new(dest))?);
                groups.color.modern.weights = None;
            }
            Command::BlendFuncSeparate(words) => groups.color.modern.weights = Some(known(Weights::new(words))?),
            Command::BlendEquation(color, alpha) => {
                let (color, alpha) = (known(Equation::new(color))?, known(Equation::new(alpha))?);
                groups.color.modern.color = color;
                groups.color.modern.alpha = alpha;
            }
            Command::BlendColor(tint) => groups.color.modern.tint = tint.map(unit),
            Command::LogicOp(logic) => groups.color.logic = known(LogicOp::new(logic))?,
            Command::ColorMask(mask) => groups.color.mask = mask,
            Command::IndexMask(mask) => groups.color.index_mask = mask & self.format.index_mask(),
            Command::ClearColor(color) => groups.color.clear = color.map(unit),
            Command::ClearIndex(index) => groups.color.clear_index = self.format.held_index(index),
            Command::ClearDepth(depth) => groups.depth.clear = depth.clamp(0.0, 1.0),
            Command::ClearStencil(value) => groups.stencil.clear = stencil(value.cast_unsigned()),
            Command::ClearAccum(color) => groups.clear_accum = color.map(|part| part.clamp(-1.0, 1.0)),
            Command::DepthFunc(compare) => groups.depth.compare = known(Compare::new(compare))?,
            Command::DepthMask(write) => groups.depth.write = write,
            Command::StencilFunc(compare, reference, mask) => {
                groups.stencil.compare = known(Compare::new(compare))?;
                groups.stencil.reference = held(reference);
                groups.stencil.mask = stencil(mask);
            }
            Command::StencilOp([fail, depth_fail, pass]) => groups.stencil.operations = [known(StencilOp::new(fail))?, known(StencilOp::new(depth_fail))?, known(StencilOp::new(pass))?],
            Command::StencilMask(mask) => groups.stencil.write = stencil(mask),
            Command::Color(color) => {
                groups.current.color = color;
                self.track_color();
            }
            Command::TexCoord(coords) => groups.current.set_unit_coords(TEXTURE0, coords),
            Command::ActiveTexture(unit) => {
                let unit = unit.checked_sub(TEXTURE0).filter(|unit| *unit < IMAGE_UNITS).ok_or(GlError::InvalidEnum)?;
                self.activate(unit);
            }
            Command::MultiTexCoord(unit, coords) => groups.current.set_unit_coords(unit, coords),
            Command::Normal(normal) => groups.current.normal = normal,
            Command::Index(index) => groups.current.index = index,
            Command::Edge(edge) => groups.current.edge = edge,
            Command::Light(light, name, value) => self.set_light(light, name, value)?,
            Command::LightModel(name, value) => self.set_scene(name, value)?,
            Command::Material(face, name, value) => self.set_material(face, name, value)?,
            Command::ColorMaterial(face, color) => {
                groups.lighting.tracking = (known(Face::new(face))?, known(Tracked::new(color))?);
                self.track_color();
            }
            Command::Fog(FOG_COLOR, value) => groups.fog.set_color(value.many()?),
            Command::Fog(name, value) => groups.fog.set(known(FogScalar::new(name))?, value.first())?,
            Command::PixelStore(name, value) => self.set_store(name, value)?,
            Command::PixelTransfer(name, value) => groups.transfer.set(known(TransferValue::new(name))?, value),
            Command::ClipPlane(plane, equation) => self.set_plane(plane, equation)?,
            Command::DrawBuffer(side) => self.set_draw_buffer(side)?,
            Command::ReadBuffer(side) => self.set_read_buffer(side)?,
            Command::PixelZoom(zoom) => groups.transfer.zoom = zoom,
            Command::PushAttrib(mask) => self.push_attributes(Mask(mask))?,
            Command::PopAttrib => self.pop_attributes(shared)?,
            Command::BindTexture(target, name) => self.textures.bind(shared, known(Target::new(target))?, name)?,
            Command::TexParameter(target, name, value) => {
                let target = known(Target::new(target))?;
                self.textures.held.get_mut(target).params.set(name, value)?;
                self.textures.shared_values(target);
            }
            Command::TexEnv(target, name, value) => self.set_env(Ask { of: target, name }, value)?,
            Command::TexGen(axis, name, value) => {
                let change = GenChange::new(Ask { of: axis, name }, value)?;
                if !fixed {
                    return Err(GlError::InvalidOperation);
                }
                self.set_gen(change);
            }
        }
        Ok(())
    }
}

impl Context {
    /// glDrawBuffer。結んでいるフレームバッファーがあれば、その選び方を変える。
    fn set_draw_buffer(&mut self, side: u32) -> Result<(), GlError> {
        if let Some(chosen) = self.framebuffers.select(side, false) {
            return chosen;
        }
        let side = known(Side::new(side))?;
        self.groups.color.draw = self.format.drawn(side)?;
        Ok(())
    }

    /// glReadBuffer。結んでいるフレームバッファーがあれば、その選び方を変える。
    fn set_read_buffer(&mut self, side: u32) -> Result<(), GlError> {
        if let Some(chosen) = self.framebuffers.select(side, true) {
            return chosen;
        }
        let side = known(Side::new(side))?;
        self.groups.read = self.format.read(side)?;
        Ok(())
    }
}
