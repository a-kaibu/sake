//! 描画の文脈: 状態と、行列の積み場と、状態の積み場と、最初の誤り。

use crate::select::Selection;
use crate::shape::two_side::Latch;
use sake_geom::Size;
use crate::framebuffer::Framebuffers;
use crate::texture::cloth::Slopes;
use crate::array::{Arrays, Saved};
use sake_save::Save;
use crate::enable::{Group, Mask};
use crate::error::GlError;
use crate::format::Format;
use crate::list::Draft;
use crate::maps::Maps;
use crate::matrix::{Made, Matrix};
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

mod stacks;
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
    pub modelview: Stack<MODELVIEW_DEPTH>,
    /// 投影。
    pub projection: Stack<OTHER_DEPTH>,
    /// テクスチャの座標。
    pub texture: Stack<OTHER_DEPTH>,
    /// 単位の番号ごとの仕舞ってある、テクスチャの座標の行列。今の単位の欄は使わず、並びの先の単位は初めの積み場。
    pub parked: Vec<Stack<OTHER_DEPTH>>,
}

/// 積んだ状態 (glPushAttrib)。
#[derive(Clone, Debug, PartialEq, Save)]
struct Pushed {
    /// 戻す組。
    mask: Mask,
    /// 組ごとの状態。
    groups: Groups,
    /// 単位の番号の順の、テクスチャの名前と値。
    held: Vec<Pair<Held>>,
}

/// 描画の文脈。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Context {
    /// 画素の形式。
    pub format: Format,
    /// 組ごとの状態。
    pub groups: Groups,
    /// 行列。
    pub matrices: Matrices,
    /// 渡す画像の、ゲストのメモリの並び (GL_UNPACK_*)。
    pub unpack: Store,
    /// 受け取る画像の、ゲストのメモリの並び (GL_PACK_*)。
    pub pack: Store,
    /// 画素の表。
    pub maps: Maps,
    /// glBegin から glEnd までの間、つなぎ方。
    pub drawing: Option<Primitive>,
    /// glBegin の後に渡された頂点。
    pub batch: Batch,
    /// 窓の中の glRect を GL_NEVER の奥行きの検査で描いたことがあるか。
    pub primed: bool,
    /// 文脈の持つテクスチャの状態。
    pub textures: Textures,
    /// テクスチャの座標の傾き。線と滑らかな三角形の段の選び方が読む。
    pub slopes: Slopes,
    /// 前に確かめた画素の変え方が色を変えるときの、画像の持たない成分の値 ([`Context::settle_transfer`])。
    pub absent: Option<[f32; 4]>,
    /// 作っているリスト (glNewList)。
    pub draft: Option<Draft>,
    /// 呼んでいるリストの深さ。
    pub depth: u32,
    /// 最後に作り始めたリストの作り方の語 (GL_LIST_MODE)。
    pub list_mode: u32,
    /// 深さの限りに当たったか。
    pub overflowed: bool,
    /// 一番外の呼び出しが始まったときのリストの名前の基。
    pub call_base: u32,
    /// 頂点の配列。
    pub arrays: Arrays,
    /// 積んだ頂点の配列と画像の並び (glPushClientAttrib)。
    pub(crate) client: Vec<Saved>,
    /// 使っているプログラム (glUseProgram)。0 は固定の機能。
    pub program: u32,
    /// 最後の描画で効いていた両面の色の入り切り。
    pub(crate) latch: Latch,
    /// フレームバッファーと、結んでいるもの。
    pub framebuffers: Framebuffers,
    /// 積んだ状態 (glPushAttrib)。
    saved: Vec<Pushed>,
    /// 選択の描き方 (glSelectBuffer・glRenderMode) と名前の積み場。
    pub selection: Selection,
    /// 前の glGetError から後の最初の誤り。
    error: Option<GlError>,
    /// 法線の行列を一度でも作ったか。作るまでの間、glRasterPos の球の写像は法線を回さない。
    pub woken: bool,
}

impl Context {
    /// 形式 `format` の、幅 `width`・高さ `height` の面に初めて付けた文脈。
    ///
    /// # 契約
    /// - 後: 初めの状態、単位行列、空の積み場、誤り無し @test(only_the_first_error_is_kept)
    #[must_use]
    pub fn new(format: Format, Size { width, height }: Size<u32>) -> Context {
        Context { format, groups: Groups::new(format, Size { width, height }), matrices: Matrices::default(), unpack: Store::START, maps: Maps::default(), pack: Store::START, drawing: None, batch: Batch::START, primed: false, woken: false, textures: Textures::START, absent: None, draft: None, depth: 0, list_mode: 0, overflowed: false, slopes: Slopes { across: [0.0; 3], up: [0.0; 3] }, call_base: 0, arrays: Arrays::START, client: Vec::new(), program: 0, latch: Latch::default(), framebuffers: Framebuffers::default(), saved: Vec::new(), selection: Selection::START, error: None }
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
    /// - 後: 覚えていた最初の誤りで、覚えは消える。glBegin と glEnd の間は、GDI Generic は [`GlError::InvalidOperation`] を答えて覚えていた誤りもそれに替え、互換パックは何も答えず先の誤りを残す @test(only_the_first_error_is_kept) @test(sake::guests glcalc::the_default_host_matches_windows)
    pub fn ask_error(&mut self) -> Option<GlError> {
        if self.drawing.is_some() {
            // 互換パックは 0 を返し、先の誤りを残す。GDI Generic は GL_INVALID_OPERATION に替えて返す。
            if self.groups.exact {
                self.record(GlError::InvalidOperation);
                return None;
            }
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

    /// 今の種類の行列。
    pub(crate) const fn stack_top(&self) -> Matrix {
        match self.groups.matrix {
            MatrixMode::Modelview => self.matrices.modelview.top(),
            MatrixMode::Projection => self.matrices.projection.top(),
            MatrixMode::Texture => self.matrices.texture.top(),
        }
    }

    /// 今の種類の行列に掛けた呼び出しの種類を覚える。
    pub(crate) const fn note_kinds(&mut self, made: Made) {
        match self.groups.matrix {
            MatrixMode::Modelview => self.matrices.modelview.note(made),
            MatrixMode::Projection => self.matrices.projection.note(made),
            MatrixMode::Texture => self.matrices.texture.note(made),
        }
    }

    /// 今の種類の行列の種類を、中身から数え直すものにする。
    pub(crate) const fn forget_kinds(&mut self) {
        match self.groups.matrix {
            MatrixMode::Modelview => self.matrices.modelview.forget(),
            MatrixMode::Projection => self.matrices.projection.forget(),
            MatrixMode::Texture => self.matrices.texture.forget(),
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
}

#[cfg(kani)]
pub(crate) mod proofs;

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
/// 乱数の入力で性質を確かめる。
mod random;
