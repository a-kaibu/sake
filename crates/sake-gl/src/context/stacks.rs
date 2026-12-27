//! 行列と属性の積み重ね。

use super::*;

impl Context {
    /// 今の種類の行列を積む (glPushMatrix)。
    ///
    /// # 契約
    /// - 拒む: 積み場が一杯なら [`GlError::StackOverflow`]
    /// - 後: 選んだ積み場が一つ深くなる @test(steps_change_the_selected_matrix)
    /// - 失敗: 何も変えない @test(steps_change_the_selected_matrix)
    pub(crate) fn push_matrix(&mut self) -> Result<(), GlError> {
        match self.groups.matrix {
            MatrixMode::Modelview => self.matrices.modelview.push(),
            MatrixMode::Projection => self.matrices.projection.push(),
            MatrixMode::Texture => self.matrices.texture.push(),
        }
    }

    /// 今の種類の行列を戻す (glPopMatrix)。
    ///
    /// # 契約
    /// - 拒む: 積んだ行列が無ければ [`GlError::StackUnderflow`]
    /// - 後: 選んだ積み場が一つ浅くなる @test(steps_change_the_selected_matrix)
    /// - 失敗: 何も変えない @test(steps_change_the_selected_matrix)
    pub(crate) fn pop_matrix(&mut self) -> Result<(), GlError> {
        match self.groups.matrix {
            MatrixMode::Modelview => self.matrices.modelview.pop(),
            MatrixMode::Projection => self.matrices.projection.pop(),
            MatrixMode::Texture => self.matrices.texture.pop(),
        }
    }

    /// 状態の積み場の深さ。
    ///
    /// # 契約
    /// - 後: 積んだ数 (0 から [`ATTRIB_DEPTH`]) @test(attributes_come_back_in_order)
    #[must_use]
    pub const fn attribute_depth(&self) -> usize {
        self.saved.len()
    }

    /// 状態を積む (glPushAttrib)。
    ///
    /// # 契約
    /// - 拒む: 積み場が一杯なら [`GlError::StackOverflow`]
    /// - 後: 今の状態と `mask` を積む。今の状態は同じ @test(attributes_come_back_in_order)
    /// - 失敗: 何も変えない @test(attributes_come_back_in_order)
    pub(crate) fn push_attributes(&mut self, mask: Mask) -> Result<(), GlError> {
        if self.saved.len() >= ATTRIB_DEPTH {
            return Err(GlError::StackOverflow);
        }
        self.saved.push(Pushed { mask, groups: self.groups, held: self.textures.held, other: self.textures.other_bound().held });
        Ok(())
    }

    /// 最後に積んだ状態の、積んだときの組を戻す (glPopAttrib)。
    ///
    /// # 契約
    /// - 拒む: 積んだ状態が無ければ [`GlError::StackUnderflow`]。積んだ名前が別の種類のテクスチャになっていれば [`GlError::InvalidOperation`]
    /// - 後: 積んだときの `mask` の組だけが戻る @test(attributes_come_back_in_order)
    /// - 失敗: 変えうる self, shared — 別の種類のテクスチャになった名前は、名前と値だけが戻る @test(sake-gl texture::tests::popped_attributes_bind_again)
    pub(crate) fn pop_attributes(&mut self, shared: &mut Shared) -> Result<(), GlError> {
        let Pushed { mask, groups, held, other } = self.saved.pop().ok_or(GlError::StackUnderflow)?;
        if !mask.has(Group::Texture) {
            self.groups.restore(&groups, mask);
            return Ok(());
        }
        // 積んだときの単位に替えてから戻し、両方の単位の名前を束ね直す。
        self.activate(groups.other.active);
        self.groups.restore(&groups, mask);
        let mut bound = self.textures.give_back(shared, &held);
        self.textures.switch_unit();
        bound = bound.and(self.textures.give_back(shared, &other));
        self.textures.switch_unit();
        bound?;
        Ok(())
    }

    /// 描く前に状態を確かめる。
    ///
    /// # 契約
    /// - 後: 画素の変え方を確かめ ([`Context::settle_transfer`])、貼るテクスチャがあれば、今の値を他の文脈にも見せる @test(sake-gl texture::cloth::tests::values_reach_other_contexts_when_drawn) @test(sake::guests gltexown::the_default_host_matches_windows)
    pub fn settle(&mut self, shared: &mut Shared) {
        self.settle_transfer();
        let dressed = self.cloths(shared).map(|cloth| cloth.is_some());
        let active = self.groups.other.active;
        for (unit, dressed) in [0, 1].into_iter().zip(dressed) {
            if !dressed {
                continue;
            }
            let other = unit != active;
            if other {
                self.textures.switch_unit();
            }
            let mut groups = self.groups;
            if other {
                groups.switch_unit();
            }
            self.textures.settle(shared, Cloth::target(&groups));
            if other {
                self.textures.switch_unit();
            }
        }
    }
}
