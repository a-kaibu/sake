//! 状態の値の形。

use super::*;

/// 据えた頂点の並び。
///
/// 実機 (guest/d3d9own.golden): SetFVF(0) は、最後に据えたのが宣言 (NULL も) なら何も変えず、形か、まだ何も据えていなければ要素の無い宣言を据える。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// まだ何も据えていない。
    Unset,
    /// SetFVF の形。
    Form(u32),
    /// SetVertexDeclaration の宣言。
    Declared {
        /// 宣言のオブジェクト (NULL なら 0)。
        declaration: u32,
        /// 宣言と同じ並びの形 (無ければ 0)。
        form: u32,
    },
}

impl Layout {
    /// [`Key::Layout`] の三語 (宣言のオブジェクト・形・どれか)。
    ///
    /// # 契約
    /// - 後: [`Layout::from_words`] の逆 @kani(d3d9_layout_round_trip)
    #[must_use]
    pub const fn words(self) -> [u32; 3] {
        match self {
            Layout::Unset => [0; 3],
            Layout::Form(form) => [0, form, 1],
            Layout::Declared { declaration, form } => [declaration, form, 2],
        }
    }

    /// 三語から。
    ///
    /// # 契約
    /// - 拒む: [`Layout::words`] の作らない語なら `None`
    /// - 後: [`Layout::words`] の逆 @kani(d3d9_layout_round_trip)
    #[must_use]
    pub const fn from_words(words: [u32; 3]) -> Option<Self> {
        match words {
            [0, 0, 0] => Some(Layout::Unset),
            [0, form, 1] => Some(Layout::Form(form)),
            [declaration, form, 2] => Some(Layout::Declared { declaration, form }),
            _ => None,
        }
    }

    /// GetFVF の答え。
    ///
    /// # 契約
    /// - 後: 据えた形か、宣言と同じ並びの形。無ければ 0 @test(sake::guests d3d9own::the_default_host_matches_windows)
    #[must_use]
    pub const fn form(self) -> u32 {
        match self {
            Layout::Unset => 0,
            Layout::Form(form) | Layout::Declared { form, .. } => form,
        }
    }
}

/// D3DRS_ZENABLE。
pub const Z_ENABLE: Key = Key::Render(7);
/// 深度の面を持つ装置の D3DRS_ZENABLE の最初の値 (D3DZB_TRUE)。
pub(super) const Z_ON: [u32; 1] = [1];

/// 一つの状態の値の語。一語と三語 (頂点の流れと並び) の値は領域を取らない。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Words {
    /// 一語。
    One(u32),
    /// 三語。
    Three([u32; 3]),
    /// 一語でも三語でもない語の並び。
    Many(Box<[u32]>),
}

impl Words {
    /// 語の並び。
    ///
    /// # 契約
    /// - 後: 全ての語 @test(sake::guests d3d9param::the_default_host_matches_windows)
    #[must_use]
    pub fn all(&self) -> &[u32] {
        match self {
            Words::One(word) => std::slice::from_ref(word),
            Words::Three(words) => words,
            Words::Many(words) => words,
        }
    }
}

impl From<u32> for Words {
    /// # 契約
    /// - 後: 一語の値 @test(sake::guests d3d9state::the_default_host_matches_windows)
    fn from(word: u32) -> Self {
        Words::One(word)
    }
}

impl From<&[u32]> for Words {
    /// # 契約
    /// - 後: `words` の写し @test(sake::guests d3d9param::the_default_host_matches_windows)
    fn from(words: &[u32]) -> Self {
        match words {
            [word] => Words::One(*word),
            &[first, second, third] => Words::Three([first, second, third]),
            _ => Words::Many(words.into()),
        }
    }
}
