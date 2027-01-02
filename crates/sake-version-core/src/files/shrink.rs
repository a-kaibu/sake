//! 全ての大きさ (資源の長さの 2 倍 + 4) より小さい入れ物へ書くもの。Windows 実機 (guest/verroom.golden) で測った。A 版と W 版は同じ。
//!
//! 書く資源の長さ n は (大きさ - 4) / 2 を 4 の倍数へ切り下げたもの。根の固定情報の終わり (92) より小さい入れ物は何も書かずに失敗し、
//! 他は根の wLength を n にして初めの n バイトと印 "FE2X" を書く。固定情報の終わりより 4 大きい入れ物から成功し、n が固定情報の終わりに
//! 届かなければ、固定情報の終わりまでを書き直す (印は消える)。

#[cfg(test)]
mod tests;

use sake_num::host_len;

use crate::SIGNATURE;
use crate::tree::{find, node_len};

/// 根の固定情報 (VS_FIXEDFILEINFO) のバイト数。
const FIXED: u16 = 52;

/// 小さい入れ物への答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shrunk {
    /// 何も書かずに失敗する (ERROR_INSUFFICIENT_BUFFER)。
    Short,
    /// 書いて失敗する (ERROR_INVALID_DATA)。
    Cut(Vec<u8>),
    /// 書いて成功する。
    Fitted(Vec<u8>),
}

/// 版の情報の資源 `resource` の、大きさ `size` の入れ物へ書くもの。根に固定情報の無い資源は測っていないので `None`。
///
/// # 契約
/// - 前: `size` は全ての大きさより小さい @caller
/// - 後: 書くバイトは `size` より短く、根の wLength は書く資源の長さ @test(prop_the_written_part_fits_the_room) @test(sake::guests verroom::the_default_host_matches_windows)
#[must_use]
pub fn shrink(resource: &[u8], size: u32) -> Option<Shrunk> {
    let root = find(resource, b"").ok().flatten()?;
    if root.len != FIXED || root.text || node_len(resource) != Some(resource.len()) {
        return None;
    }
    let value_end = root.at.checked_add(usize::from(FIXED))?;
    let room = host_len(size);
    if room < value_end {
        return Some(Shrunk::Short);
    }
    let length = (room.checked_sub(4)? / 2) & !3;
    let [low, high] = u16::try_from(length).ok()?.to_le_bytes();
    let fits = room >= value_end.checked_add(4)?;
    let mut written = if fits && length < value_end {
        resource.get(..value_end)?.to_vec()
    } else {
        let mut kept = resource.get(..length)?.to_vec();
        kept.extend_from_slice(&SIGNATURE);
        kept
    };
    *written.first_mut()? = low;
    *written.get_mut(1)? = high;
    Some(if fits { Shrunk::Fitted(written) } else { Shrunk::Cut(written) })
}
