//! キー操作の補助の設定 (SPI_GETSTICKYKEYS・SPI_GETTOGGLEKEYS・SPI_GETFILTERKEYS と、それぞれの SPI_SET*)。
//!
//! 始めの値と、cbSize の合わないときの書き方は Windows 実機 (guest/dxutwin.golden) で測り、build.rs が表にする (build/spi.rs の
//! `access_keys`)。設定は書き換えた値を覚え、後の読む操作が返す。

use sake_save::Save;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

include!(concat!(env!("OUT_DIR"), "/access_keys_table.rs"));

/// 補助の設定の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 固定キー (STICKYKEYS)。
    Sticky,
    /// 切り替えキー (TOGGLEKEYS)。
    Toggle,
    /// フィルターキー (FILTERKEYS)。
    Filter,
}

/// 読むか書くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// SPI_GET*。
    Get(Kind),
    /// SPI_SET*。
    Set(Kind),
}

/// 操作の番号の種類。
///
/// # 契約
/// - 拒む: 補助の設定の六つの操作でなければ `None`
/// - 後: 読む操作は偶数、書く操作はその次の番号 @test(reading_follows_the_sizes) @kani(user_access_actions)
#[must_use]
pub const fn action(number: u32) -> Option<Access> {
    match number {
        0x32 => Some(Access::Get(Kind::Filter)),
        0x33 => Some(Access::Set(Kind::Filter)),
        0x34 => Some(Access::Get(Kind::Toggle)),
        0x35 => Some(Access::Set(Kind::Toggle)),
        0x3A => Some(Access::Get(Kind::Sticky)),
        0x3B => Some(Access::Set(Kind::Sticky)),
        _ => None,
    }
}

/// 操作の uiParam と、構造の cbSize。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sizes {
    /// uiParam。
    pub param: u32,
    /// cbSize。
    pub size: u32,
}

/// 読む操作が構造の cbSize の後ろへ書く語と成否。最後のエラーは変えない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    /// cbSize の後ろに書く語。
    pub words: Vec<u32>,
    /// 答え。
    pub ok: bool,
}

/// 今の設定 (各々の構造の cbSize の後の語)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct AccessKeys {
    #[save(1)]
    sticky: [u32; 1],
    #[save(2)]
    toggle: [u32; 1],
    #[save(3)]
    filter: [u32; 5],
}

impl Default for AccessKeys {
    fn default() -> AccessKeys {
        AccessKeys { sticky: STICKY_KEYS, toggle: TOGGLE_KEYS, filter: FILTER_KEYS }
    }
}

impl AccessKeys {
    /// 設定 `kind` の語。
    ///
    /// # 契約
    /// - 後: cbSize の後の語 @test(sake::guests dxutwin::the_default_host_matches_windows)
    #[must_use]
    pub const fn words(&self, kind: Kind) -> &[u32] {
        match kind {
            Kind::Sticky => &self.sticky,
            Kind::Toggle => &self.toggle,
            Kind::Filter => &self.filter,
        }
    }

    /// 設定 `kind` の語を `words` で書き換える。
    ///
    /// # 契約
    /// - 後: 先頭から `words` の分 (多くても設定の語の数) を書き換える @test(writing_changes_only_that_setting) @test(sake::guests spikeys::the_default_host_matches_windows)
    pub fn set(&mut self, kind: Kind, words: &[u32]) {
        let slots: &mut [u32] = match kind {
            Kind::Sticky => &mut self.sticky,
            Kind::Toggle => &mut self.toggle,
            Kind::Filter => &mut self.filter,
        };
        for (slot, word) in slots.iter_mut().zip(words) {
            *slot = *word;
        }
    }

    /// uiParam と cbSize が `asked` の構造へ設定 `kind` を読む答え。
    ///
    /// # 契約
    /// - 拒む: 構造より大きいのが片方だけなら `None`
    /// - 後: [`fits`] なら cbSize の後の語を書いて TRUE。違えば FALSE で、最後のエラーは変えず、両方が構造より大きいのでなければ cbSize の後の語を 0 にする @test(sake::guests dxutwin::the_default_host_matches_windows) @test(sake::guests spikeys::the_default_host_matches_windows)
    #[must_use]
    pub fn read(&self, kind: Kind, asked: Sizes) -> Option<Reading> {
        let Sizes { param, size } = asked;
        let words = self.words(kind);
        if fits(kind, asked) {
            return Some(Reading { words: words.to_vec(), ok: true });
        }
        let most = struct_size(kind);
        let cleared = match (param > most, size > most) {
            (true, true) => Vec::new(),
            (false, false) => vec![0; words.len()],
            (true, false) | (false, true) => return None,
        };
        Some(Reading { words: cleared, ok: false })
    }
}

/// 設定 `kind` の操作が受ける uiParam と cbSize か。
///
/// # 契約
/// - 後: cbSize が構造の大きさで、uiParam が 0 かその大きさなら真 @test(sake::guests spikeys::the_default_host_matches_windows) @test(reading_follows_the_sizes) @kani(user_access_actions)
#[must_use]
pub const fn fits(kind: Kind, Sizes { param, size }: Sizes) -> bool {
    size == struct_size(kind) && (param == 0 || param == size)
}

/// 構造の大きさ (cbSize の値)。
///
/// # 契約
/// - 後: 固定キーと切り替えキーは 8、フィルターキーは 24 @test(reading_follows_the_sizes) @kani(user_access_actions)
#[must_use]
pub const fn struct_size(kind: Kind) -> u32 {
    match kind {
        Kind::Sticky | Kind::Toggle => 8,
        Kind::Filter => 24,
    }
}
