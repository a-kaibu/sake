//! DC と、SaveDC で積んだ状態。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_num::Clamped as _;
use sake_save::Save;

use super::DcState;
use crate::dc::Hgdi;

/// DC。現在の状態に加えて、SaveDC で積んだ状態をその DC 自身が持つ。
///
/// 積み場は DC の状態ではないので、SaveDC の写しには入らない。DC を消せば積み場も
/// そのオブジェクトと一緒に消える。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct Dc {
    /// 現在の状態。
    state: DcState,
    /// SaveDC で積んだ状態 (深さは 1 始まりで、積んだ数)。RestoreDC で戻すと、戻した深さとその上は捨てる。
    saved: Vec<DcState>,
}

/// 現在の状態と積み場を写す。読むだけの API は 状態の関数 で積み場を写さない。
impl Clone for Dc {
    fn clone(&self) -> Dc {
        Dc { state: self.state.clone(), saved: self.saved.clone() }
    }
}

impl Dc {
    /// 作ったばかりの DC。
    #[must_use]
    pub const fn new(state: DcState) -> Self {
        Dc { state, saved: Vec::new() }
    }

    /// 現在の状態。
    #[must_use]
    pub const fn state(&self) -> &DcState {
        &self.state
    }

    /// 書き換える現在の状態。
    pub const fn state_mut(&mut self) -> &mut DcState {
        &mut self.state
    }

    /// SaveDC で保存した全状態 (積んだ順) と、現在の状態を一度ずつ返す。
    pub fn states(&self) -> impl Iterator<Item = &DcState> {
        self.saved.iter().chain([&self.state])
    }

    /// `SaveDC` で積んである状態の数。
    #[must_use]
    pub const fn depth(&self) -> usize {
        self.saved.len()
    }

    /// 現在の状態を積み、積んだ数を返す。
    pub fn save(&mut self) -> u32 {
        self.saved.push(self.state.clone());
        u32::clamped(self.saved.len())
    }

    /// RestoreDC の `level` が指す、積んだ状態。指すものが無ければ `None`。
    #[must_use]
    pub fn snapshot(&self, level: i32) -> Option<&DcState> {
        self.saved.get(restore_index(self.saved.len(), level)?)
    }

    /// `level` が指す状態に戻し、戻した深さとその上を捨てる。戻す前と捨てた状態が選んでいたビットマップを返す。指すものが無ければ
    /// 何も変えずに `None`。
    ///
    /// 模様を並べる原点は、戻したブラシの原点になる。フォントは [`ChosenFont::chosen`] で戻す。
    pub fn restore(&mut self, level: i32) -> Option<Vec<Hgdi>> {
        let index = restore_index(self.saved.len(), level)?;
        let old = self.state.bitmap();
        let restored = self.saved.get_mut(index)?;
        let font = self.state.font.chosen(restored.font.handle());
        core::mem::swap(&mut self.state, restored);
        self.state.font = font;
        self.state.attributes.restore_brush();
        let dropped = self.saved.drain(index..).skip(1).filter_map(|state| state.bitmap());
        Some(old.into_iter().chain(dropped).collect())
    }
}

/// 正なら 1 始まり、負なら末尾から数えた保存位置。0 と範囲外の深さは `None`。
fn restore_index(depth: usize, level: i32) -> Option<usize> {
    let n = usize::try_from(level.unsigned_abs()).ok()?;
    if n == 0 || n > depth {
        return None;
    }
    if level > 0 { n.checked_sub(1) } else { depth.checked_sub(n) }
}
