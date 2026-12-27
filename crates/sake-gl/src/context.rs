//! 描画の文脈: 状態と、行列の積み場と、状態の積み場と、最初の誤り。

use sake_geom::Size;
use crate::texture::cloth::Slopes;
use crate::array::{Arrays, Saved};
use sake_save::Save;
use crate::enable::{Group, Mask};
use crate::error::GlError;
use crate::format::Format;
use crate::list::Draft;
use crate::maps::Maps;
use crate::matrix::Matrix;
use crate::names::{MatrixMode, Primitive};
use crate::number::narrow;
use crate::pixel::Store;
use crate::shape::Batch;
use crate::stack::Stack;
use crate::shared::Shared;
use crate::state::Groups;
use crate::texture::{Held, Pair, Textures};
use crate::texture::cloth::Cloth;
use crate::transfer::Change;

/// 物の座標の行列の積み場の深さ (GL_MAX_MODELVIEW_STACK_DEPTH)。
pub const MODELVIEW_DEPTH: usize = 32;
/// 投影とテクスチャの行列の積み場の深さ。
pub const OTHER_DEPTH: usize = 10;
/// 状態の積み場の深さ (GL_MAX_ATTRIB_STACK_DEPTH)。
pub const ATTRIB_DEPTH: usize = 16;

/// 行列の積み場。
#[derive(Clone, Debug, Default, PartialEq, Save)]
pub struct Matrices {
    /// 物の座標から目の座標へ。
    #[save(1)]
    pub modelview: Stack<MODELVIEW_DEPTH>,
    /// 投影。
    #[save(2)]
    pub projection: Stack<OTHER_DEPTH>,
    /// テクスチャの座標。
    #[save(3)]
    pub texture: Stack<OTHER_DEPTH>,
    /// 今の単位でない方の、テクスチャの座標。
    #[save(4, absent = Matrices::default().texture)]
    pub other_texture: Stack<OTHER_DEPTH>,
}

/// 積んだ状態 (glPushAttrib)。
#[derive(Clone, Debug, PartialEq, Save)]
struct Pushed {
    /// 戻す組。
    #[save(1)]
    mask: Mask,
    /// 組ごとの状態。
    #[save(2)]
    groups: Groups,
    /// 今のテクスチャの名前と値。
    #[save(3, absent = Textures::START.held)]
    held: Pair<Held>,
    /// 今の単位でない方の、テクスチャの名前と値。
    #[save(4, absent = Textures::START.held)]
    other: Pair<Held>,
}

/// 描画の文脈。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Context {
    /// 画素の形式。
    #[save(1)]
    pub format: Format,
    /// 組ごとの状態。
    #[save(2)]
    pub groups: Groups,
    /// 行列。
    #[save(3)]
    pub matrices: Matrices,
    /// 渡す画像の、ゲストのメモリの並び (GL_UNPACK_*)。
    #[save(4)]
    pub unpack: Store,
    /// 受け取る画像の、ゲストのメモリの並び (GL_PACK_*)。
    #[save(5)]
    pub pack: Store,
    /// 画素の表。
    #[save(6)]
    pub maps: Maps,
    /// glBegin から glEnd までの間、つなぎ方。
    #[save(7)]
    pub drawing: Option<Primitive>,
    /// glBegin の後に渡された頂点。
    #[save(8)]
    pub batch: Batch,
    /// 窓の中の glRect を GL_NEVER の奥行きの検査で描いたことがあるか。
    #[save(9)]
    pub primed: bool,
    /// 文脈の持つテクスチャの状態。
    #[save(13, absent = Textures::START)]
    pub textures: Textures,
    /// テクスチャの座標の傾き。線と滑らかな三角形の段の選び方が読む。
    #[save(22, absent = Slopes { across: [0.0; 3], up: [0.0; 3] })]
    pub slopes: Slopes,
    /// 前に確かめた画素の変え方が色を変えるときの、画像の持たない成分の値 ([`Context::settle_transfer`])。
    #[save(14, absent = None)]
    pub absent: Option<[f32; 4]>,
    /// 作っているリスト (glNewList)。
    #[save(15, absent = None)]
    pub draft: Option<Draft>,
    /// 呼んでいるリストの深さ。
    #[save(16, absent = 0)]
    pub depth: u32,
    /// 最後に作り始めたリストの作り方の語 (GL_LIST_MODE)。
    #[save(17, absent = 0)]
    pub list_mode: u32,
    /// 深さの限りに当たったか。
    #[save(18, absent = false)]
    pub overflowed: bool,
    /// 一番外の呼び出しが始まったときのリストの名前の基。
    #[save(19, absent = 0)]
    pub call_base: u32,
    /// 頂点の配列。
    #[save(20, absent = Arrays::START)]
    pub arrays: Arrays,
    /// 積んだ頂点の配列と画像の並び (glPushClientAttrib)。
    #[save(21, absent = Vec::new())]
    pub(crate) client: Vec<Saved>,
    /// 積んだ状態 (glPushAttrib)。
    #[save(10)]
    saved: Vec<Pushed>,
    /// 前の glGetError から後の最初の誤り。
    #[save(11)]
    error: Option<GlError>,
    /// 法線の行列を一度でも作ったか。作るまでの間、glRasterPos の球の写像は法線を回さない。
    #[save(12, absent = false)]
    pub woken: bool,
}

impl Context {
    /// 形式 `format` の、幅 `width`・高さ `height` の面に初めて付けた文脈。
    ///
    /// # 契約
    /// - 後: 初めの状態、単位行列、空の積み場、誤り無し @test(only_the_first_error_is_kept)
    #[must_use]
    pub fn new(format: Format, Size { width, height }: Size<u32>) -> Context {
        Context { format, groups: Groups::new(format, Size { width, height }), matrices: Matrices::default(), unpack: Store::START, maps: Maps::default(), pack: Store::START, drawing: None, batch: Batch::START, primed: false, woken: false, textures: Textures::START, absent: None, draft: None, depth: 0, list_mode: 0, overflowed: false, slopes: Slopes { across: [0.0; 3], up: [0.0; 3] }, call_base: 0, arrays: Arrays::START, client: Vec::new(), saved: Vec::new(), error: None }
    }

    /// glBegin と glEnd の外か。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間は [`GlError::InvalidOperation`] @test(only_the_first_error_is_kept)
    /// - 後: 外なら成功 @test(only_the_first_error_is_kept)
    /// - 失敗: 何も変えない @test(only_the_first_error_is_kept)
    pub const fn outside(&self) -> Result<(), GlError> {
        if self.drawing.is_some() { Err(GlError::InvalidOperation) } else { Ok(()) }
    }

    /// 今の画素の変え方。
    ///
    /// # 契約
    /// - 後: 今の変え方と表 @test(sake-gl texture::upload::tests::images_are_read_back)
    #[must_use]
    pub const fn change(&self) -> Change<'_> {
        Change { transfer: &self.groups.transfer, maps: &self.maps }
    }

    /// 画素の変え方を確かめる。glGetTexImage は、確かめたときに色を変えるものだったかだけで、今の変え方を通すかを決める。
    ///
    /// # 契約
    /// - 後: 色を変えるなら、無い色を 0、無いアルファを 1 として変えた値を覚える @test(sake-gl texture::upload::tests::images_are_read_back) @test(sake::guests gltexread::the_default_host_matches_windows)
    pub fn settle_transfer(&mut self) {
        let change = self.change();
        self.absent = change.recolors().then(|| change.color([0.0, 0.0, 0.0, 1.0]).map(narrow));
    }

    /// 誤り `error` を記録する。
    ///
    /// # 契約
    /// - 後: 覚えている誤りが無ければ `error` を覚える。あれば何も変えない @test(only_the_first_error_is_kept)
    pub fn record(&mut self, error: GlError) {
        self.error.get_or_insert(error);
    }

    /// リストに取っておいた誤り `error` を行う。
    ///
    /// # 契約
    /// - 後: 覚えている誤りが無いか [`GlError::InvalidOperation`] なら `error` を覚える。他は何も変えない @test(list_errors_replace_only_invalid_operations) @test(sake::guests gllist::the_default_host_matches_windows)
    pub const fn replay(&mut self, error: GlError) {
        if matches!(self.error, None | Some(GlError::InvalidOperation)) {
            self.error = Some(error);
        }
    }

    /// 前の誤りを `error` に替える (リストを呼んでいない glCallLists の引数の誤り)。
    ///
    /// # 契約
    /// - 後: `error` を覚える @test(list_errors_replace_only_invalid_operations) @test(sake::guests gllist::the_default_host_matches_windows)
    pub const fn replace_error(&mut self, error: GlError) {
        self.error = Some(error);
    }

    /// 最初の誤りを取り出す (glGetError)。
    ///
    /// # 契約
    /// - 拒む: 覚えている誤りが無ければ `None` @test(only_the_first_error_is_kept)
    /// - 後: 覚えていた最初の誤りで、覚えは消える。glBegin と glEnd の間は [`GlError::InvalidOperation`] を答え、覚えていた誤りもそれに替わる @test(only_the_first_error_is_kept) @test(sake::guests glcalc::the_default_host_matches_windows)
    pub const fn ask_error(&mut self) -> Option<GlError> {
        if self.drawing.is_some() {
            self.error = Some(GlError::InvalidOperation);
            return self.error;
        }
        self.error.take()
    }

    /// 今の種類の行列を `next` の値にする。
    ///
    /// # 契約
    /// - 後: [`MatrixMode`] の選ぶ積み場の今の行列だけが `next` の返す値になる @test(steps_change_the_selected_matrix)
    pub fn step(&mut self, next: impl FnOnce(&Matrix) -> Matrix) {
        match self.groups.matrix {
            MatrixMode::Modelview => self.matrices.modelview.load(next(&self.matrices.modelview.top())),
            MatrixMode::Projection => self.matrices.projection.load(next(&self.matrices.projection.top())),
            MatrixMode::Texture => self.matrices.texture.load(next(&self.matrices.texture.top())),
        }
    }

    /// 今の種類の行列を単位行列にする (glLoadIdentity)。
    ///
    /// # 契約
    /// - 後: 選んだ積み場の今の行列と覚えた逆行列だけが単位行列になる @test(steps_change_the_selected_matrix)
    pub(crate) const fn reset_matrix(&mut self) {
        match self.groups.matrix {
            MatrixMode::Modelview => self.matrices.modelview.reset(),
            MatrixMode::Projection => self.matrices.projection.reset(),
            MatrixMode::Texture => self.matrices.texture.reset(),
        }
    }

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

    /// 今のテクスチャの単位を `unit` 番 (0 か 1) にする (glActiveTexture)。
    ///
    /// # 契約
    /// - 後: 単位ごとの状態・束ね・テクスチャの行列が、その単位のものになる @test(sake-gl context::tests::units_keep_their_own_state)
    pub const fn activate(&mut self, unit: u32) {
        Context::trade_to(&mut self.groups, &mut self.textures, &mut self.matrices, unit);
    }

    /// [`Context::activate`] を、文脈の欄ごとに受けて行う。
    pub(crate) const fn trade_to(groups: &mut Groups, textures: &mut Textures, matrices: &mut Matrices, unit: u32) {
        if groups.other.active != unit {
            groups.switch_unit();
            textures.switch_unit();
            core::mem::swap(&mut matrices.texture, &mut matrices.other_texture);
        }
    }

    /// 今の状態で描く画素に貼る、単位ごとのテクスチャ。
    ///
    /// # 契約
    /// - 拒む: [`Cloth::new`] の拒む状態の単位は `None`
    /// - 後: 単位ごとの今の名前のテクスチャ @test(sake-gl texture::cloth::tests::a_second_cloth_goes_over_the_first)
    #[must_use]
    pub fn cloths<'a>(&'a self, shared: &'a Shared) -> [Option<Cloth<'a>>; 2] {
        Context::woven(self.format, &self.groups, &self.textures, shared)
    }

    /// [`Context::cloths`] を、文脈の描く値の欄だけから作るもの (形を描く間は、他の欄を書き換える)。
    ///
    /// # 契約
    /// - 後: 単位ごとの今の名前のテクスチャ @test(sake-gl texture::cloth::tests::a_second_cloth_goes_over_the_first)
    pub(crate) fn woven<'a>(format: Format, groups: &Groups, textures: &'a Textures, shared: &'a Shared) -> [Option<Cloth<'a>>; 2] {
        [0, 1].map(|unit| {
            let mut own = *groups;
            let mut bound = textures.bound();
            if own.other.active != unit {
                own.switch_unit();
                bound = textures.other_bound();
            }
            Cloth::new(format, &own, |target| (textures.object_of(shared, &bound, target), bound.held.get(target).params))
        })
    }

    #[cfg(test)]
    pub(crate) fn cloth<'a>(&'a self, shared: &'a Shared) -> Option<Cloth<'a>> {
        let [cloth, _] = Context::layered(self.cloths(shared));
        cloth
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

#[cfg(kani)]
pub(crate) mod proofs;

#[cfg(test)]
pub(crate) mod tests {
    use sake_geom::Size;
    use super::{ATTRIB_DEPTH, Context};
    use crate::enable::Cap;
    use crate::enable::Mask;
    use crate::error::GlError;
    use crate::format::Number;
    use crate::matrix::Matrix;
    use crate::shared::Shared;
    use crate::names::{MatrixMode, Primitive};

    pub(crate) fn context() -> Context {
        Context::new(Number::new(1).unwrap().format(), Size { width: 16, height: 16 })
    }

    #[test]
    fn units_keep_their_own_state() {
        let mut context = Context::new(Number::new(1).unwrap().format(), Size { width: 8, height: 8 });
        context.groups.enables.switch(Cap::Texture2d, true);
        context.matrices.texture.load(Matrix::IDENTITY.scaled(2.0, 1.0, 1.0));
        context.activate(1);
        assert_eq!((context.groups.enables.has(Cap::Texture2d), context.matrices.texture.top()), (false, Matrix::IDENTITY));
        context.activate(1);
        context.activate(0);
        assert_eq!((context.groups.enables.has(Cap::Texture2d), context.matrices.texture.top()), (true, Matrix::IDENTITY.scaled(2.0, 1.0, 1.0)));
    }

    #[test]
    fn only_the_first_error_is_kept() {
        let mut context = context();
        assert_eq!(context.ask_error(), None);
        context.record(GlError::InvalidEnum);
        context.record(GlError::InvalidValue);
        assert_eq!((context.ask_error(), context.ask_error()), (Some(GlError::InvalidEnum), None));
        // glBegin と glEnd の間の glGetError は、覚えていた誤りを GL_INVALID_OPERATION に替える。
        context.record(GlError::InvalidEnum);
        assert_eq!(context.outside(), Ok(()));
        context.drawing = Some(Primitive::Points);
        assert_eq!(context.outside(), Err(GlError::InvalidOperation));
        assert_eq!(context.ask_error(), Some(GlError::InvalidOperation));
        context.drawing = None;
        assert_eq!((context.ask_error(), context.ask_error()), (Some(GlError::InvalidOperation), None));
    }

    #[test]
    fn steps_change_the_selected_matrix() {
        let moved = Matrix::translation(1.0, 2.0, 3.0);
        for (mode, limit) in [(MatrixMode::Modelview, 32), (MatrixMode::Projection, 10), (MatrixMode::Texture, 10)] {
            let mut context = context();
            context.groups.matrix = mode;
            assert_eq!(context.pop_matrix(), Err(GlError::StackUnderflow));
            for _ in 1..limit {
                context.push_matrix().unwrap();
            }
            assert_eq!(context.push_matrix(), Err(GlError::StackOverflow));
            context.step(|_| moved);
            let tops = [context.matrices.modelview.top(), context.matrices.projection.top(), context.matrices.texture.top()];
            assert_eq!(tops.iter().filter(|top| **top == moved).count(), 1);
            let depths = [context.matrices.modelview.depth(), context.matrices.projection.depth(), context.matrices.texture.depth()];
            assert_eq!(depths.iter().filter(|depth| **depth == limit).count(), 1);
            context.reset_matrix();
            assert_eq!([context.matrices.modelview.top(), context.matrices.projection.top(), context.matrices.texture.top()], [Matrix::IDENTITY; 3]);
            context.pop_matrix().unwrap();
        }
    }

    #[test]
    fn attributes_come_back_in_order() {
        let mut context = context();
        assert_eq!(context.pop_attributes(&mut Shared::default()), Err(GlError::StackUnderflow));
        for size in 0..ATTRIB_DEPTH {
            context.groups.point_size = f32::from(u8::try_from(size).unwrap());
            context.push_attributes(Mask(0x2)).unwrap();
        }
        assert_eq!(context.push_attributes(Mask(0x2)), Err(GlError::StackOverflow));
        context.groups.line.width = 9.0;
        context.pop_attributes(&mut Shared::default()).unwrap();
        assert_eq!((context.attribute_depth(), context.groups.point_size, context.groups.line.width), (15, 15.0, 9.0));
        context.pop_attributes(&mut Shared::default()).unwrap();
        assert_eq!(context.groups.point_size, 14.0);
    }
}

#[cfg(test)]
/// 乱数の入力で性質を確かめる。
mod random {
    use sake_geom::Size;
    use proptest::prelude::*;

    use sake_num::{Absent, OrAbsent};

    use super::Context;
    use crate::command::{Command, Given};
    use crate::enable::{Cap, Mask};
    use crate::error::GlError;
    use crate::format::Number;
    use crate::shared::Shared;
    use crate::texture::Target;

    fn context() -> Context {
        Context::new(Number::new(1).unwrap().format(), Size { width: 8, height: 8 })
    }

    fn errors() -> impl Strategy<Value = GlError> {
        prop_oneof![Just(GlError::InvalidEnum), Just(GlError::InvalidValue), Just(GlError::InvalidOperation), Just(GlError::StackOverflow)]
    }

    proptest! {
        #[test]
        fn units_and_their_state_come_back(on in any::<[bool; 2]>(), unit in 0u32..2, later in 0u32..2, coords in proptest::collection::vec(-4i8..4, 0..5), mode in prop_oneof![Just(260.0f32), Just(8448.0)]) {
            let mut context = context();
            let shared = Shared::default();
            context.activate(unit);
            context.groups.enables.switch(Cap::Texture2d, on[0]);
            context.groups.other.enables.switch(Cap::Texture2d, on[1]);
            let saved = context.groups;
            // 単位ごとの機能は入れ替わり、他の機能は変わらない。
            let (mut mine, mut theirs) = (saved.enables, saved.other.enables);
            mine.trade_units(&mut theirs);
            prop_assert_eq!([mine.has(Cap::Texture2d), theirs.has(Cap::Texture2d), mine.has(Cap::Dither)], [on[1], on[0], true]);
            // どの単位にいても、積んだものは単位ごとに戻る。
            context.activate(later);
            context.groups.enables.switch(Cap::Texture2d, !context.groups.enables.has(Cap::Texture2d));
            let current = context.groups.other.active;
            context.groups.restore(&saved, Mask(0x2000));
            prop_assert_eq!(context.groups.other.active, current);
            let of = |unit: u32| if context.groups.other.active == unit { context.groups.enables.has(Cap::Texture2d) } else { context.groups.other.enables.has(Cap::Texture2d) };
            prop_assert_eq!([of(unit), of(unit ^ 1)], on);
            // 束ねの指すテクスチャは、束ねの種類のもの。
            let bound = context.textures.bound();
            prop_assert_eq!(context.textures.object_of(&shared, &bound, Target::Plane).target, Target::Plane);
            let values: Vec<f32> = coords.iter().map(|value| f32::from(*value)).collect();
            let Command::MultiTexCoord(word, filled) = Command::multi_tex_coord(unit, &values) else { return Err(TestCaseError::fail("coords")) };
            prop_assert_eq!((word, filled.first().copied(), filled.last().copied()), (unit, Some(values.first().copied().absent(Absent::Omitted, 0.0)), Some(values.get(3).copied().absent(Absent::Omitted, 1.0))));
            prop_assert_eq!(Command::TexEnv(0x2300, 0x2200, Given::One(mode)).is_modern(), mode == 260.0);
        }

        #[test]
        fn replayed_errors_replace_only_invalid_operations(before in proptest::option::of(errors()), error in errors()) {
            let mut context = context();
            if let Some(before) = before {
                context.record(before);
            }
            context.replay(error);
            let expected = match before {
                None | Some(GlError::InvalidOperation) => error,
                Some(kept) => kept,
            };
            prop_assert_eq!(context.error, Some(expected));
        }

        /// 赤をずらすときだけ、画像の持たない成分の値を覚える。
        #[test]
        fn settled_transfers_remember_the_missing_parts(bias in prop_oneof![Just(0.0f32), 0.01f32..1.0]) {
            let mut context = context();
            context.apply(&mut Shared::default(), &Command::PixelTransfer(0xd15, bias)).unwrap();
            context.settle_transfer();
            prop_assert_eq!(context.absent, (bias != 0.0).then_some([bias, 0.0, 0.0, 1.0]));
        }
    }
}
