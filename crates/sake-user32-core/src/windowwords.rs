//! ウィンドウごとの、ゲストが読み書きする値 (GetWindowLong の GWLP_USERDATA と追加のバイト)。
//!
//! ポインタの幅の値は二つの語で覚える: LONG の関数は下の語だけを読み、書くと上の語は 0 に戻る。値を持つウィンドウだけをキーにした表に
//! 覚え、覚えの無いウィンドウは 0 と空の追加のバイト。

#[cfg(test)]
mod tests;

pub mod calls;

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Hwnd;

/// 一つのウィンドウの値。
#[derive(Debug, Default, Save)]
struct Held {
    /// GWLP_USERDATA。
    user_data: u64,
    /// GWLP_ID の上の語 (下の語は家族の中の番号)。
    id_high: u32,
    /// クラスが決めた追加のバイト (長さは作ってから変わらない)。
    extra: Box<[u8]>,
}

/// 値を持つウィンドウの表。
#[derive(Debug, Default, Save)]
pub struct WindowWords(BTreeMap<Hwnd, Held>);

impl WindowWords {
    /// 作ったウィンドウ `hwnd` に、0 の追加のバイトを `length` バイト持たせる。
    ///
    /// # 契約
    /// - 後: `length` が 0 でなければ、`hwnd` の追加のバイトは `length` 個の 0 @test(the_words_follow_the_window_records)
    pub fn reserve(&mut self, hwnd: Hwnd, length: usize) {
        if length != 0 {
            self.0.entry(hwnd).or_default().extra = vec![0; length].into();
        }
    }

    /// `hwnd` の GWLP_USERDATA。
    ///
    /// # 契約
    /// - 後: 書いた値。書いていなければ 0 @test(the_words_follow_the_window_records)
    #[must_use]
    pub fn user_data(&self, hwnd: Hwnd) -> u64 {
        self.0.get(&hwnd).map(|held| held.user_data).absent(Absent::NotFound, 0)
    }

    /// `hwnd` の GWLP_USERDATA を `value` にして、前の値を返す。
    ///
    /// # 契約
    /// - 後: 値が `value` @test(the_words_follow_the_window_records)
    pub fn set_user_data(&mut self, hwnd: Hwnd, value: u64) -> u64 {
        core::mem::replace(&mut self.0.entry(hwnd).or_default().user_data, value)
    }

    /// `hwnd` の GWLP_ID の上の語。
    ///
    /// # 契約
    /// - 後: 書いた語。書いていなければ 0 @test(the_words_follow_the_window_records)
    #[must_use]
    pub fn id_high(&self, hwnd: Hwnd) -> u32 {
        self.0.get(&hwnd).map(|held| held.id_high).absent(Absent::NotFound, 0)
    }

    /// `hwnd` の GWLP_ID の上の語を `value` にする。
    ///
    /// # 契約
    /// - 後: 語が `value` @test(the_words_follow_the_window_records)
    pub fn set_id_high(&mut self, hwnd: Hwnd, value: u32) {
        self.0.entry(hwnd).or_default().id_high = value;
    }

    /// `hwnd` の追加のバイト。
    ///
    /// # 契約
    /// - 後: [`WindowWords::reserve`] の長さのバイト。持たないウィンドウは空 @test(the_words_follow_the_window_records)
    #[must_use]
    pub fn extra(&self, hwnd: Hwnd) -> &[u8] {
        self.0.get(&hwnd).map(|held| &*held.extra).absent(Absent::NotFound, &[])
    }

    /// `hwnd` の追加のバイトを書くために借りる。長さは変えられない。
    ///
    /// # 契約
    /// - 後: [`WindowWords::extra`] と同じ範囲 @test(the_words_follow_the_window_records)
    #[must_use]
    pub fn extra_mut(&mut self, hwnd: Hwnd) -> &mut [u8] {
        match self.0.get_mut(&hwnd) {
            Some(held) => &mut held.extra,
            None => &mut [],
        }
    }

    /// 壊したウィンドウ `hwnd` の値を捨てる。
    ///
    /// # 契約
    /// - 後: `hwnd` の値は覚えの無いウィンドウと同じ。他は変わらない @test(the_words_follow_the_window_records)
    pub fn forget(&mut self, hwnd: Hwnd) {
        self.0.remove(&hwnd);
    }
}
