//! MMIOINFO のバイトの形。番地の幅の欄 (pIOProc・htask・pchBuffer・pchNext・pchEndRead・pchEndWrite・hmmio) は x64 で 8 バイトで、
//! 詰めて並ぶ (mmsystem.h は 1 バイト詰め)。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Argument;
use sake_winapi::step::{Halt, refuse_fault};
use sake_winapi::word::Word;

use super::run::refused;
use super::{File, INFO_WORDS, MmioCase};

#[cfg(test)]
mod tests;

/// x64 の MMIOINFO の大きさ。
pub const WIDE_LEN: usize = 100;

/// 番地の幅の欄の、語の順の位置 (pIOProc・htask・pchBuffer・pchNext・pchEndRead・pchEndWrite・hmmio)。
const POINTERS: [usize; 7] = [2, 4, 6, 7, 8, 9, 17];
/// 読んで使わない番地の欄 (hmmio)。
const IGNORED: usize = 17;

/// MMIOINFO の大きさ。
///
/// # 契約
/// - 後: 32 ビットは 72、x64 は 100 @test(prop_info_bytes_round_trip)
#[must_use]
pub const fn len(word: Word) -> usize {
    match word {
        Word::Narrow => 72,
        Word::Wide => WIDE_LEN,
    }
}

/// MMIOINFO の wErrorRet の位置。
///
/// # 契約
/// - 後: 32 ビットは 12、x64 は 16 @test(prop_info_bytes_round_trip)
#[must_use]
pub const fn error_ret_at(word: Word) -> u32 {
    match word {
        Word::Narrow => 12,
        Word::Wide => 16,
    }
}

/// 手続きの LPARAM に渡す 32 ビットの値。x64 へは、符号つき (LONG) なら符号を広げる。
///
/// # 契約
/// - 後: 32 ビットは値、x64 は広げた値 @test(prop_lparams_are_widened)
#[must_use]
pub fn lparam(value: u32, signed: bool, word: Word) -> Argument {
    match word {
        Word::Narrow => Argument::Value(value),
        Word::Wide if signed => Argument::LongPtr(i64::from(value.cast_signed()).cast_unsigned()),
        Word::Wide => Argument::LongPtr(u64::from(value)),
    }
}

/// `at` の MMIOINFO を読む。
///
/// # 契約
/// - 拒む: 読めない番地か、使う番地の欄が 4 GB 以上
/// - 後: 幅の形の欄の状態 @test(sake::guests x64mmiowrite::the_default_host_matches_windows)
///
/// # Errors
///
/// 読めない MMIOINFO。
pub fn read(guest: &mut Guest<'_>, at: Va, word: Word) -> Result<File, Halt> {
    let bytes = refuse_fault(guest.read_vec(at, len(word)), MmioCase::UnreadableMmioInfo)?;
    File::from_bytes(&bytes, word).ok_or_else(|| refused(MmioCase::UnreadableMmioInfo))
}

impl File {
    /// 番号 `handle` の MMIOINFO のバイト。番地の欄の上の 32 ビットは 0。
    ///
    /// # 契約
    /// - 後: [`len`] バイトで、[`File::from_bytes`] で同じ状態に戻る @test(prop_info_bytes_round_trip) @test(sake::guests x64mmiowrite::the_default_host_matches_windows)
    #[must_use]
    pub fn bytes(&self, handle: u32, word: Word) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(len(word));
        for (slot, value) in self.words(handle).iter().enumerate() {
            bytes.extend_from_slice(&value.to_le_bytes());
            if word == Word::Wide && POINTERS.contains(&slot) {
                bytes.extend_from_slice(&[0; 4]);
            }
        }
        bytes
    }

    /// MMIOINFO のバイトからの状態。
    ///
    /// # 契約
    /// - 拒む: 長さが足りないか、使う番地の欄が 4 GB 以上なら `None`
    /// - 後: [`File::from_words`] の状態 @test(prop_info_bytes_round_trip) @test(sake::guests x64mmiowrite::the_default_host_matches_windows)
    #[must_use]
    pub fn from_bytes(bytes: &[u8], word: Word) -> Option<File> {
        let mut words = [0; INFO_WORDS];
        let mut fours = bytes.get(..len(word))?.as_chunks::<4>().0.iter();
        for (slot, value) in words.iter_mut().enumerate() {
            *value = u32::from_le_bytes(*fours.next()?);
            if word == Word::Wide && POINTERS.contains(&slot) {
                let high = u32::from_le_bytes(*fours.next()?);
                if high != 0 && slot != IGNORED {
                    return None;
                }
            }
        }
        Some(File::from_words(words))
    }
}
