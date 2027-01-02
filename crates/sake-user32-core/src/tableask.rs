//! モジュールの資源の表 (メニュー・アクセラレータの表) の内容を呼び出し元に尋ねる頼み。

use sake_winapi::encoding::{Encoding, Letters};
use sake_kernel32_core::resources::names::{Hash, key_at};
use sake_pe::Key;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Ask, Halt};

#[cfg(test)]
mod tests;

/// モジュールの資源の表から引くもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableResource {
    /// 資源の種類の番号。
    pub kind: u16,
    /// モジュール (0 なら実行ファイル)。
    pub module: u32,
    /// 資源の名前。
    pub key: Key,
}

/// 資源の内容の番地とバイト。
pub type Found = (u32, Vec<u8>);

impl Ask for TableResource {
    type Reply = Option<Found>;
}

/// `name` の資源の名前を読む。W 版 (`L`) は "#" と十進の数を番号と読み、A 版の "#" の名前は測っていない。
///
/// # Errors
/// 読めない番地と扱わない名前。
///
/// # 契約
/// - 後: 上の規則の鍵 @test(only_the_wide_version_reads_a_hashed_name_as_a_number)
pub fn name_at<L: Letters>(guest: Guest<'_>, name: Va) -> Result<Key, Halt> {
    let (width, hash) = if L::ENCODING == Encoding::Wide { (Encoding::Wide, Hash::Number) } else { (Encoding::Ansi, Hash::Refuse) };
    key_at(guest, (width, name.get()), hash)
}
