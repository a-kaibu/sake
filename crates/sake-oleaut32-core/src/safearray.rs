//! ゲストの SAFEARRAY の記述の読み書き。関数は [`calls`]、並びと計算は [`crate::descriptor`] と [`crate::layout`]。
//!
//! 全て Windows 実機 (guest/samake.golden・guest/sause.golden・guest/saown.golden) で測った。

use sake_num::host_len;
use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use crate::address::Shifted;
use crate::cases::Oleaut32Case;
use crate::descriptor::{Data, bounds_len, data_field, head, indices_len};
use crate::layout::{self, Bound, Owned, place};

pub mod access;
pub mod bytes;
pub mod calls;
pub mod copy;
pub mod destroy;
pub(crate) mod elements;
pub mod make;
pub mod redim;

/// S_OK。
pub const S_OK: u32 = 0;
/// E_INVALIDARG。
pub const E_INVALIDARG: u32 = 0x8007_0057;
/// E_UNEXPECTED (錠の数の端)。
pub const E_UNEXPECTED: u32 = 0x8000_FFFF;
/// DISP_E_OVERFLOW。
pub const DISP_E_OVERFLOW: u32 = 0x8002_000A;
/// DISP_E_BADINDEX。
pub const DISP_E_BADINDEX: u32 = 0x8002_000B;

/// 途中で決まった終わり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fail {
    /// 失敗の HRESULT (や 0) を返す。
    Code(u32),
    /// 答えずに止まる。
    Halt(Halt),
}

impl From<Halt> for Fail {
    fn from(halt: Halt) -> Self {
        Self::Halt(halt)
    }
}

/// 途中の答え `done` を関数の答えにする。
pub(crate) const fn settled(done: Result<u32, Fail>) -> Result<Answer, Halt> {
    match done {
        Ok(value) | Err(Fail::Code(value)) => Ok(Answer::new(value)),
        Err(Fail::Halt(halt)) => Err(halt),
    }
}

/// 番地 `start` から `offset` バイト後ろ。
const fn after(start: u32, offset: u32) -> Va {
    Va::new(Shifted { base: start, by: offset }.address())
}

/// 番地 `at` の範囲 `count` 個 (置いてある順)。
///
/// # Errors
///
/// 読めない番地は access violation。
pub fn bounds_at(guest: &mut Guest<'_>, at: Va, count: u16) -> Result<Vec<Bound>, Halt> {
    let bytes = guest.read_vec(at, host_len(bounds_len(count)))?;
    Ok(bytes.as_chunks::<8>().0.iter().map(|bytes| Bound::from_bytes(*bytes)).collect())
}

/// 番地 `at` の 32 ビットの添字 `count` 個。
fn indices_at(guest: &mut Guest<'_>, at: Va, count: u16) -> Result<Vec<i32>, Halt> {
    let bytes = guest.read_vec(at, host_len(indices_len(count)))?;
    Ok(bytes.as_chunks::<4>().0.iter().map(|bytes| i32::from_le_bytes(*bytes)).collect())
}

/// ゲストの記述の、範囲の前までの欄。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub struct Array {
    /// 記述の番地。
    pub at: u32,
    /// 次元の数。
    pub dims: u16,
    /// FADF_* の旗。
    pub features: u16,
    /// 要素の大きさ。
    pub element: u32,
    /// 錠の数。
    pub locks: u32,
    /// データの番地 (無ければ 0)。
    pub data: u32,
    /// 呼んだプログラムの番地の幅。記述の欄の場所が決まる。
    pub word: Word,
}

impl Array {
    /// 番地 `at` の記述。
    ///
    /// # 契約
    /// - 拒む: NULL は `null` の答え、読めない番地は access violation
    /// - 後: 記述の欄 @test(sake::guests sause::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 上の拒むもの。
    pub fn read(guest: &mut Guest<'_>, (at, word): (Va, Word), null: u32) -> Result<Self, Fail> {
        if at.get() == 0 {
            return Err(Fail::Code(null));
        }
        let [a, b, c, d, e, f, g, h, i, j, k, l] = guest.read::<12>(at)?;
        let [m, n, o, p] = guest.read::<4>(after(at.get(), data_field(word)))?;
        Ok(Self {
            at: at.get(),
            dims: u16::from_le_bytes([a, b]),
            features: u16::from_le_bytes([c, d]),
            element: u32::from_le_bytes([e, f, g, h]),
            locks: u32::from_le_bytes([i, j, k, l]),
            data: u32::from_le_bytes([m, n, o, p]),
            word,
        })
    }

    /// 旗 `flag` のどれかが立っているか。
    #[must_use]
    pub const fn has(self, flag: u16) -> bool {
        self.features & flag != 0
    }

    /// データの番地と要素の大きさ。
    #[must_use]
    pub const fn stored(self) -> Data {
        Data { at: self.data, element: self.element }
    }

    /// 範囲の置き場所。
    #[must_use]
    pub const fn bounds(self) -> Va {
        after(self.at, head(self.word))
    }

    /// 旗を `features` にする。
    ///
    /// # Errors
    ///
    /// 書けない番地は access violation。
    pub fn set_features(self, guest: &mut Guest<'_>, features: u16) -> Result<(), Halt> {
        guest.write(after(self.at, 2), &features.to_le_bytes())
    }

    /// 錠の数を `locks` にする。
    ///
    /// # Errors
    ///
    /// 書けない番地は access violation。
    pub fn set_locks(self, guest: &mut Guest<'_>, locks: u32) -> Result<(), Halt> {
        guest.write(after(self.at, 8), &locks.to_le_bytes())
    }

    /// データの番地を `data` にする。
    ///
    /// # Errors
    ///
    /// 書けない番地は access violation。
    pub fn set_data(self, guest: &mut Guest<'_>, data: u32) -> Result<(), Halt> {
        guest.write(after(self.at, data_field(self.word)), &self.word.address(data))
    }

    /// 要素の持つ、放すもの。数の配列なら `None`。
    ///
    /// # 契約
    /// - 拒む: レコードの配列 (FADF_RECORD) は `Unsupported`
    /// - 後: [`layout::owned`] @test(sake::guests saown::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 上の拒むもの。
    pub fn owned(self) -> Result<Option<Owned>, Halt> {
        if self.has(layout::RECORD) {
            return Err(Halt::Refused(Oleaut32Case::RecordArray.into()));
        }
        Ok(layout::owned(self.features))
    }

    /// 番地 `indices` の添字の要素の番地。
    ///
    /// # 契約
    /// - 拒む: データが無ければ E_INVALIDARG、範囲の外なら DISP_E_BADINDEX の答え
    /// - 後: データの始めから [`place`] の位置 @test(sake::guests sause::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 上の拒むもの。
    pub fn element_at(self, guest: &mut Guest<'_>, indices: u32) -> Result<Va, Fail> {
        if self.data == 0 {
            return Err(Fail::Code(E_INVALIDARG));
        }
        let bounds = bounds_at(guest, self.bounds(), self.dims)?;
        let indices = indices_at(guest, Va::new(indices), self.dims)?;
        place(self.element, &bounds, &indices).map(|offset| after(self.data, offset)).ok_or(Fail::Code(DISP_E_BADINDEX))
    }
}
