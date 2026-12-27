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

mod units;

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
pub(crate) mod tests;

#[cfg(test)]
/// 乱数の入力で性質を確かめる。
mod random;
