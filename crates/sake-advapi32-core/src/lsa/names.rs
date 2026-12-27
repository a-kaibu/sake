//! LSA の名前を引く関数の答え: 特権の名前と、返す `LSA_UNICODE_STRING` の中身 (Windows 実機 guest/lsaname.golden)。
//!
//! `LSA_UNICODE_STRING` は長さと入れ物の大きさ (バイト、16 ビット) と文字の番地で、x64 は番地の前に 4 バイトの詰め物がある。
//! 返すブロックは構造体の直後に文字と終わりの 0 を置き、`LsaFreeMemory` が一度に返せる。

#[cfg(test)]
mod tests;

use super::Access;
use crate::privilege;

/// POLICY_LOOKUP_NAMES。
const LOOKUP_NAMES: u32 = 0x0800;
/// STATUS_INVALID_SERVER_STATE (POLICY_LOOKUP_NAMES を持たないハンドルの名前引き)。
pub const INVALID_SERVER_STATE: u32 = 0xC000_00DC;
/// STATUS_NO_SUCH_PRIVILEGE。
pub const NO_SUCH_PRIVILEGE: u32 = 0xC000_0060;

/// 権利 `access` のポリシーで引く、番号 `luid` の特権の名前。
///
/// # 契約
/// - 拒む: POLICY_LOOKUP_NAMES が無ければ [`INVALID_SERVER_STATE`]、特権の番号でなければ [`NO_SUCH_PRIVILEGE`]
/// - 後: [`privilege::name`] の名前 @test(sake-advapi32-core::lsa::names tests::a_privilege_is_named_only_with_the_lookup_right)
pub fn privilege_name(access: Access, luid: u64) -> Result<&'static str, u32> {
    if access.0 & LOOKUP_NAMES == 0 {
        return Err(INVALID_SERVER_STATE);
    }
    u32::try_from(luid).ok().and_then(privilege::name).ok_or(NO_SUCH_PRIVILEGE)
}

/// 返す文字列のブロックの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointers {
    /// 32 ビットのプログラム。
    Narrow,
    /// x64 のプログラム。
    Wide,
}

impl Pointers {
    /// `LSA_UNICODE_STRING` のバイト数。
    const fn header(self) -> u32 {
        match self {
            Self::Narrow => 8,
            Self::Wide => 16,
        }
    }
}

/// ASCII の名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Name(pub &'static str);

impl Name {
    /// 文字のバイト数 (終わりの 0 を含まない)。表の名前は短い。
    fn length(self) -> Option<u16> {
        u16::try_from(self.0.len().checked_mul(2)?).ok()
    }

    /// 構造体と文字を入れるブロックのバイト数。
    ///
    /// # 契約
    /// - 拒む: 長さが 16 ビットに入らなければ `None`
    /// - 後: 構造体、文字、終わりの 0 の和 @test(sake-advapi32-core::lsa::names tests::the_block_reads_back_as_the_name)
    #[must_use]
    pub fn block_size(self, pointers: Pointers) -> Option<u32> {
        pointers.header().checked_add(u32::from(self.length()?.checked_add(2)?))
    }

    /// 番地 `at` に置くブロックの中身。
    ///
    /// # 契約
    /// - 拒む: 長さが 16 ビットに入らないか、番地が 32 ビットを越えれば `None`
    /// - 後: [`Name::block_size`] バイトで、番地は構造体の直後の文字を指す @test(sake-advapi32-core::lsa::names tests::the_block_reads_back_as_the_name)
    #[must_use]
    pub fn block(self, at: u32, pointers: Pointers) -> Option<Vec<u8>> {
        let length = self.length()?;
        let text = at.checked_add(pointers.header())?;
        let mut block = Vec::new();
        block.extend_from_slice(&length.to_le_bytes());
        block.extend_from_slice(&length.checked_add(2)?.to_le_bytes());
        match pointers {
            Pointers::Narrow => block.extend_from_slice(&text.to_le_bytes()),
            Pointers::Wide => {
                block.extend_from_slice(&[0; 4]);
                block.extend_from_slice(&u64::from(text).to_le_bytes());
            }
        }
        for unit in self.0.bytes().chain([0]) {
            block.extend_from_slice(&u16::from(unit).to_le_bytes());
        }
        Some(block)
    }
}
