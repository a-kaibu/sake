//! 名前と値で状態を置く呼び出し。

use super::*;

impl Context {
    /// テクスチャの座標の作り方を変える (glTexGen)。目の座標の面は今の行列の逆行列の転置で写す。
    ///
    /// # 契約
    /// - 後: その座標のその値だけが変わる。逆行列は目の座標の面でだけ作る @test(sake::guests gltexenv::the_default_host_matches_windows)
    pub(super) fn set_gen(&mut self, change: GenChange) {
        let exact = self.groups.exact;
        let change = change.seen(|| self.matrices.modelview.inverse_transposed(exact));
        self.groups.gens.set(change);
    }

    /// 望みを変える (glHint)。
    ///
    /// # 契約
    /// - 拒む: 知らない語は [`GlError::InvalidEnum`]
    /// - 後: `target` の望みだけが変わる @test(sake::guests glset::the_default_host_matches_windows)
    /// - 失敗: 何も変えない @test(unknown_words_change_nothing)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Result<(), GlError>)]
    pub(super) fn set_hint(&mut self, target: u32, mode: u32) -> Result<(), GlError> {
        let (target, mode) = (known(HintTarget::new(target))?, known(HintMode::new(mode))?);
        self.groups.hints.set(target, mode);
        Ok(())
    }

    /// 画像の並びを変える (glPixelStore)。
    ///
    /// # 契約
    /// - 拒む: 知らない名前は [`GlError::InvalidEnum`]、[`crate::pixel::Store::set`] の拒む値は [`GlError::InvalidValue`]
    /// - 後: 渡す画像か受け取る画像の、その値だけが変わる @test(sake::guests glset::the_default_host_matches_windows)
    /// - 失敗: 何も変えない @test(sake::guests glset::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, Amount) -> Result<(), GlError>)]
    pub(super) fn set_store(&mut self, name: u32, value: Amount) -> Result<(), GlError> {
        let which = |base: u32| StoreValue::new(name.checked_sub(base)?.checked_add(StoreValue::SwapBytes.word())?);
        match (which(StoreValue::SwapBytes.word()), which(PACK_SWAP_BYTES)) {
            (Some(which), _) => self.unpack.set(which, value),
            (None, Some(which)) => self.pack.set(which, value),
            (None, None) => Err(GlError::InvalidEnum),
        }
    }

    /// 切り取る面を、今の行列で目の座標の式にして覚える (glClipPlane)。
    ///
    /// # 契約
    /// - 拒む: 面でない語は [`GlError::InvalidEnum`]
    /// - 後: その面の式だけが変わる @test(sake::guests glcalc::the_default_host_matches_windows)
    /// - 失敗: 何も変えない @test(sake::guests glset::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, [f64; 4]) -> Result<(), GlError>)]
    pub(super) fn set_plane(&mut self, plane: u32, equation: [f64; 4]) -> Result<(), GlError> {
        let index = known(index_from(plane, Cap::ClipPlane0.word(), self.groups.clip_planes()))?;
        let equation = equation.map(narrow);
        let seen = self.matrices.modelview.inverse_transposed(self.groups.exact).apply(equation);
        if let Some(slot) = self.groups.planes.get_mut(index) {
            *slot = seen;
        }
        Ok(())
    }

    /// 光の全体の値を変える (glLightModel)。
    ///
    /// # 契約
    /// - 拒む: 知らない名前と、一つの数で渡した環境光は [`GlError::InvalidEnum`]
    /// - 後: その値だけが変わる @test(vector_names_need_a_vector)
    /// - 失敗: 何も変えない @test(unknown_words_change_nothing)
    #[flux_rs::spec(fn(&mut Self, u32, Given) -> Result<(), GlError>)]
    pub(super) fn set_scene(&mut self, name: u32, value: Given) -> Result<(), GlError> {
        let lighting = &mut self.groups.lighting;
        match name {
            LOCAL_VIEWER => lighting.local_viewer = value.first() != 0.0,
            TWO_SIDE => lighting.two_sided = value.first() != 0.0,
            SCENE_AMBIENT => lighting.scene = Glow::new(value.many()?),
            _ => return Err(GlError::InvalidEnum),
        }
        Ok(())
    }

    /// 光の値を変える (glLight)。
    ///
    /// # 契約
    /// - 拒む: 光か名前でない語と、一つの数で渡した並びの値は [`GlError::InvalidEnum`]、範囲の外の数は [`GlError::InvalidValue`]
    /// - 後: その光のその値だけが変わる。位置と向きは今の行列で目の座標にする @test(vector_names_need_a_vector)
    /// - 失敗: 何も変えない @test(unknown_words_change_nothing)
    #[flux_rs::spec(fn(&mut Self, u32, u32, Given) -> Result<(), GlError>)]
    pub(super) fn set_light(&mut self, light: u32, name: u32, value: Given) -> Result<(), GlError> {
        let (index, mut next) = known(self.groups.lighting.numbered(light))?;
        if let Some(vector) = LightVector::new(name) {
            let values = value.many()?;
            let [x, y, z, _] = values;
            match vector {
                LightVector::Ambient => next.ambient = Glow::new(values),
                LightVector::Diffuse => next.diffuse = Glow::new(values),
                LightVector::Specular => next.specular = Glow::new(values),
                LightVector::Position => next.place(values, &self.matrices.modelview.top()),
                // 互換パックは向きを行列の左上の 3x3 で写す。
                LightVector::SpotDirection if self.groups.exact => next.aim_by_pack([x, y, z], &self.matrices.modelview.top()),
                LightVector::SpotDirection => next.aim([x, y, z], &self.matrices.modelview.inverse_transposed(false)),
            }
        } else {
            next.set(known(LightScalar::new(name))?, value.first())?;
        }
        if let Some(slot) = self.groups.lighting.lights.get_mut(index) {
            *slot = next;
        }
        Ok(())
    }

    /// 材質の値を変える (glMaterial)。
    ///
    /// # 契約
    /// - 拒む: 面か名前でない語と、一つの数で渡した並びの値は [`GlError::InvalidEnum`]、範囲の外の鋭さは [`GlError::InvalidValue`]
    /// - 後: その面のその値だけが変わる。今の色が追う色は変えない @test(vector_names_need_a_vector)
    /// - 失敗: 何も変えない @test(unknown_words_change_nothing)
    #[flux_rs::spec(fn(&mut Self, u32, u32, Given) -> Result<(), GlError>)]
    pub(super) fn set_material(&mut self, face: u32, name: u32, value: Given) -> Result<(), GlError> {
        // 値を面の語より先に確かめる (知らない面でも、範囲の外の鋭さは GL_INVALID_VALUE)。
        let value = match name {
            SHININESS => MaterialValue::Shininess(Shininess::new(value.first())?),
            COLOR_INDEXES => {
                let [ambient, diffuse, specular, _] = value.many()?;
                MaterialValue::Indexes([ambient, diffuse, specular])
            }
            _ => MaterialValue::Color(known(Tracked::new(name))?, value.many()?),
        };
        let face = known(Face::new(face))?;
        let tracking = self.groups.enables.has(Cap::ColorMaterial);
        self.groups.lighting.set_material(face, value, tracking);
        Ok(())
    }

    /// GL_COLOR_MATERIAL が入っていれば、今の色を追う材質の色に写す。
    ///
    /// # 契約
    /// - 後: 入っていれば追う色が今の色。切れていれば何も変えない @test(the_current_color_drives_the_material)
    pub(super) fn track_color(&mut self) {
        let Current { color, .. } = self.groups.current;
        if self.groups.enables.has(Cap::ColorMaterial) {
            self.groups.lighting.track(color);
        }
    }
}

#[cfg(kani)]
mod proofs;
