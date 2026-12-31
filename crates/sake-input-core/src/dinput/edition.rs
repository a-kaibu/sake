//! dinput.dll (DirectInput 3〜7) と dinput8.dll の、同じ方法の違い。Windows 実機の値は guest/dinput5data.golden と
//! guest/dinputdata.golden。

use super::keyboard::Sizes;

/// 装置を作った DLL。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Api {
    /// dinput.dll の IDirectInputDevice。
    Classic,
    /// dinput8.dll の IDirectInputDevice8。
    Eight,
}

/// GetDeviceData の dwObjectData への答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Records {
    /// この記録で書く。
    Write(Record),
    /// 何も読まず何も書かずに DI_OK (緩衝も取得も見ない)。
    Ignore,
    /// DIERR_INVALIDPARAM (緩衝を確かめた後で)。
    Refuse,
}

/// 緩衝の記録一つの形 (バイト数だけが版で違う)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record(u32);

impl Record {
    /// 記録のバイト数。
    #[must_use]
    pub const fn bytes(self) -> u32 {
        self.0
    }

    /// この記録を `at` に書いたとき、次の記録の番地。
    ///
    /// # 契約
    /// - 後: 記録は隙間なく並ぶ (32 ビットで回る) @test(records_sit_back_to_back)
    #[must_use]
    pub const fn following(self, at: u32) -> u32 {
        at.wrapping_add(self.0)
    }
}

/// `api` の装置に、構造体の大きさが `sizes` のプログラムが大きさ `size` の DIDEVICEOBJECTDATA を頼んだときの扱い。
///
/// # 契約
/// - 後: dinput.dll は 16 だけを書き、他は何もしない。dinput8.dll は uAppData が番地の幅の大きさ (32 ビットは 20、x64 は 24) だけを書き、他は断る @test(only_one_size_is_written)
#[must_use]
pub const fn records(api: Api, size: u32, sizes: Sizes) -> Records {
    match api {
        Api::Classic if size == 16 => Records::Write(Record(16)),
        Api::Classic => Records::Ignore,
        Api::Eight if size == sizes.record => Records::Write(Record(sizes.record)),
        Api::Eight => Records::Refuse,
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Api, Record, Records, Sizes, records};

    proptest! {
        /// 次の記録までの隔たりは記録の大きさ。
        #[test]
        fn records_sit_back_to_back(at in any::<u32>(), len in any::<u32>()) {
            let record = Record(len);
            prop_assert_eq!(record.following(at).wrapping_sub(at), record.bytes());
        }

        /// 書くのは版ごとの一つの大きさだけで、書くバイト数は頼まれた大きさ。
        #[test]
        fn only_one_size_is_written(size in any::<u32>()) {
            for (api, sizes, own) in [(Api::Classic, Sizes::NARROW, 16), (Api::Eight, Sizes::NARROW, 20), (Api::Eight, Sizes::WIDE, 24)] {
                match records(api, size, sizes) {
                    Records::Write(record) => prop_assert_eq!((record.bytes(), size), (own, own)),
                    Records::Ignore | Records::Refuse => prop_assert!(size != own),
                }
            }
        }
    }
}
