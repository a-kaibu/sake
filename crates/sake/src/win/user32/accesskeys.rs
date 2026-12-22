//! キー操作の補助の設定 (SPI_GETSTICKYKEYS・SPI_GETTOGGLEKEYS・SPI_GETFILTERKEYS と、それぞれの SPI_SET*)。
//!
//! 始めの値と、cbSize の合わないときの書き方は Windows 実機 (guest/dxutwin.golden) で測り、build.rs が表にする (build/spi.rs の
//! `access_keys`)。設定は書き換えた値を覚え、後の読む操作が返す。

use super::spi::Answer;

#[cfg(kani)]
mod proofs;

include!(concat!(env!("OUT_DIR"), "/access_keys_table.rs"));

/// 補助の設定の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// 固定キー (STICKYKEYS)。
    Sticky,
    /// 切り替えキー (TOGGLEKEYS)。
    Toggle,
    /// フィルターキー (FILTERKEYS)。
    Filter,
}

/// 読むか書くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Access {
    /// SPI_GET*。
    Get(Kind),
    /// SPI_SET*。
    Set(Kind),
}

/// 操作の番号の種類。
///
/// # 契約
/// - 拒む: 補助の設定の六つの操作でなければ `None`
/// - 後: 読む操作は偶数、書く操作はその次の番号 @kani(user_access_actions)
///
/// 篩型で絞らない: 番号はどの値でも (分けるだけ)
#[flux_rs::sig(fn(u32) -> Option<Access>)]
pub(super) const fn action(number: u32) -> Option<Access> {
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

/// 今の設定 (各々の構造の cbSize の後の語)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccessKeys {
    sticky: [u32; 1],
    toggle: [u32; 1],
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
    ///
    /// 篩型で絞らない: 語はどの値でも (欄を返すだけ)
    #[flux_rs::spec(fn(&Self, Kind) -> &[u32])]
    pub(super) const fn words(&self, kind: Kind) -> &[u32] {
        match kind {
            Kind::Sticky => &self.sticky,
            Kind::Toggle => &self.toggle,
            Kind::Filter => &self.filter,
        }
    }

    /// 設定 `kind` の書き換えられる語。
    ///
    /// # 契約
    /// - 後: cbSize の後の語 @test(sake::guests spikeys::the_default_host_matches_windows)
    /// - 変える: self.sticky, self.toggle, self.filter
    ///
    /// 篩型で絞らない: 語はどの値でも (欄を返すだけ)
    #[flux_rs::spec(fn(&mut Self, Kind) -> &mut [u32])]
    pub(super) const fn words_mut(&mut self, kind: Kind) -> &mut [u32] {
        match kind {
            Kind::Sticky => &mut self.sticky,
            Kind::Toggle => &mut self.toggle,
            Kind::Filter => &mut self.filter,
        }
    }

    /// uiParam が `param`、cbSize が `size` の構造へ設定 `kind` を読む答え。
    ///
    /// # 契約
    /// - 拒む: 構造より大きいのが片方だけなら `None`
    /// - 後: [`fits`] なら cbSize の後の語を書いて TRUE。違えば FALSE で、最後のエラーは変えず、両方が構造より大きいのでなければ cbSize の後の語を 0 にする @test(sake::guests dxutwin::the_default_host_matches_windows) @test(sake::guests spikeys::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, Kind, u32, u32) -> Option<Answer>)]
    pub(super) fn read(&self, kind: Kind, param: u32, size: u32) -> Option<Answer> {
        let words = self.words(kind);
        if fits(kind, param, size) {
            return Some(Answer { offset: 4, words: words.to_vec().into(), ok: true, error: None });
        }
        let most = struct_size(kind);
        let cleared = match (param > most, size > most) {
            (true, true) => Vec::new(),
            (false, false) => vec![0; words.len()],
            (true, false) | (false, true) => return None,
        };
        Some(Answer { offset: 4, words: cleared.into(), ok: false, error: None })
    }
}

/// 設定 `kind` の操作が受ける uiParam と cbSize か。
///
/// # 契約
/// - 後: cbSize が構造の大きさで、uiParam が 0 かその大きさなら真 @test(sake::guests spikeys::the_default_host_matches_windows) @kani(user_access_actions)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::sig(fn(Kind, u32, u32) -> bool)]
pub(super) const fn fits(kind: Kind, param: u32, size: u32) -> bool {
    size == struct_size(kind) && (param == 0 || param == size)
}

/// 構造の大きさ (cbSize の値)。
///
/// # 契約
/// - 後: 固定キーと切り替えキーは 8、フィルターキーは 24 @kani(user_access_actions)
///
/// 篩型で絞らない: 決まった値を返すだけ
#[flux_rs::sig(fn(Kind) -> u32)]
pub(super) const fn struct_size(kind: Kind) -> u32 {
    match kind {
        Kind::Sticky | Kind::Toggle => 8,
        Kind::Filter => 24,
    }
}
