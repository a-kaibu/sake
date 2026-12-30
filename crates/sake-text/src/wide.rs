//! UTF-16 の文字列。

use super::*;

/// ゲストの UTF-16 の文字列 (終わりの 0 を含めない)。単位はどの値でもよい (対になっていないサロゲートも)。
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Save)]
pub struct Wide(pub(super) Vec<u16>);

impl Wide {
    /// 単位の並びから作る。
    ///
    /// # 契約
    /// - 後: `units` そのままの文字列 @test(wide_text_round_trips_through_wtf8)
    #[must_use]
    pub const fn new(units: Vec<u16>) -> Wide {
        Wide(units)
    }

    /// 単位の並び。
    ///
    /// # 契約
    /// - 後: 作ったときの単位の並び @test(wide_text_round_trips_through_wtf8)
    #[must_use]
    pub fn units(&self) -> &[u16] {
        &self.0
    }

    /// 単位の並みを取り出す。
    ///
    /// # 契約
    /// - 後: 作ったときの単位の並び @test(wide_text_round_trips_through_wtf8)
    #[must_use]
    pub fn into_units(self) -> Vec<u16> {
        self.0
    }

    /// 空か。
    ///
    /// # 契約
    /// - 後: 単位が一つも無ければ真 @test(wide_text_round_trips_through_wtf8)
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// WTF-8 の名前にする (損なわない)。
    ///
    /// # 契約
    /// - 後: 単位の並びを WTF-8 にした名前。[`Wtf8::to_units`] で同じ並びに戻る @test(wide_text_round_trips_through_wtf8)
    #[must_use]
    pub fn to_wtf8(&self) -> Wtf8 {
        Wtf8::from_units(&self.0)
    }

    /// 全ての単位が ASCII なら、そのバイトの並び。
    ///
    /// # 契約
    /// - 拒む: ASCII でない単位があれば `None`
    /// - 後: 各々の単位の下位のバイトの並び @test(ascii_wide_text_is_only_ascii)
    #[must_use]
    pub fn ascii(&self) -> Option<Vec<u8>> {
        self.0.iter().map(|unit| u8::try_from(*unit).ok().filter(u8::is_ascii)).collect()
    }
}

impl fmt::Debug for Wide {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.to_wtf8(), f)
    }
}
