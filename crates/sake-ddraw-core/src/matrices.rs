//! IDirect3DDevice の行列 (guest/d3d1dev.golden)。
//!
//! 作った行列は単位行列で、番号は 0 にならない。Windows の番号は番地で、消した番号の番地はすぐには使い回さないので、番号は
//! 増やすだけにする。知らない番号を渡すと Windows は落ちるので、呼び手は [`Refusal::Unknown`] で実行を止める。

use sake_save::Save;

/// 行列の 16 語。
pub type Matrix = [u32; 16];

/// 作ったばかりの行列。
pub const IDENTITY: Matrix = {
    const ONE: u32 = 1.0f32.to_bits();
    [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE]
};

/// 番号を受け取れない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 番号が 0。E_INVALIDARG を返す。
    Zero,
    /// 作っていないか、消した番号。実機の答えは無い。
    Unknown,
}

/// 装置の行列の表。
#[derive(Debug, Default, Save)]
pub struct Matrices {
    #[save(1)]
    entries: Vec<(u32, Matrix)>,
    /// これまでに作った数。最後に作った番号でもある。
    #[save(2)]
    made: u32,
}

impl Matrices {
    /// 単位行列を一つ作り、番号を返す。番号が尽きれば `None`。
    pub fn create(&mut self) -> Option<u32> {
        self.made = self.made.checked_add(1)?;
        self.entries.push((self.made, IDENTITY));
        Some(self.made)
    }

    fn place(&self, handle: u32) -> Result<usize, Refusal> {
        if handle == 0 {
            return Err(Refusal::Zero);
        }
        self.entries.iter().position(|(number, _)| *number == handle).ok_or(Refusal::Unknown)
    }

    /// 番号の行列。
    /// # Errors
    ///
    /// 番号が 0 か知らない番号なら [`Refusal`]。
    pub fn get(&self, handle: u32) -> Result<Matrix, Refusal> {
        let at = self.place(handle)?;
        self.entries.get(at).map(|(_, matrix)| *matrix).ok_or(Refusal::Unknown)
    }

    /// 番号の行列を置き換える。
    /// # Errors
    ///
    /// [`Matrices::get`] と同じ。
    pub fn set(&mut self, handle: u32, matrix: Matrix) -> Result<(), Refusal> {
        let at = self.place(handle)?;
        let (_, slot) = self.entries.get_mut(at).ok_or(Refusal::Unknown)?;
        *slot = matrix;
        Ok(())
    }

    /// 番号を消す。
    /// # Errors
    ///
    /// [`Matrices::get`] と同じ。
    pub fn delete(&mut self, handle: u32) -> Result<(), Refusal> {
        let at = self.place(handle)?;
        self.entries.swap_remove(at);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
