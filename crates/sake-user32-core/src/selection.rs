//! Edit の文字の選択 (EM_SETSEL の収め方)。

use core::ops::Range;

use sake_save::Save;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 選んだ文字の範囲 (始めは終わり以下)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Selection {
    /// 始め。
    #[save(1)]
    from: u32,
    /// 終わり。
    #[save(2)]
    to: u32,
}

impl Selection {
    /// 長さ `len` の文字で EM_SETSEL (`asked` は始めと終わり。始めが後ろでも、-1 でもよい) をした後の選択。
    ///
    /// # 契約
    /// - 後: モジュールの説明の範囲で、始め ≦ 終わり @kani(user_edit_selection) @test(set_selection_keeps_the_order_inside_the_text) @test(sake::guests dlgfocus::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数はどの値でも (長さに収める)
    #[must_use]
    pub const fn chosen(self, asked: Range<u32>, len: u32) -> Selection {
        let Range { start: from, end: to } = asked;
        if from == u32::MAX {
            return Selection { from: self.to, to: self.to };
        }
        let from = if from < len { from } else { len };
        let to = if to < len { to } else { len };
        if from <= to { Selection { from, to } } else { Selection { from: to, to: from } }
    }

    /// 範囲の両端。
    ///
    /// # 契約
    /// - 後: 始めと終わり @kani(user_edit_selection)
    ///
    /// 篩型で絞らない: 位置はどの値でも (写すだけ)
    #[must_use]
    pub const fn ends(self) -> (u32, u32) {
        (self.from, self.to)
    }
}
