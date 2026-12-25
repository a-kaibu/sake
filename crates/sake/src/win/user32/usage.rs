//! クラスのウィンドウの数: 生きているウィンドウの数と、一度でも作ったか。
//!
//! 一つの語に持つ: クラスの登録ごとの確保を増やさず、数だけを足して「作ったか」を書き忘れることもできない。

/// クラスのウィンドウの数。0 は一度も作っていない、n は作ったことがあって n - 1 個が生きている。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage(u32);

impl Usage {
    /// ウィンドウを一つ作った後。
    ///
    /// # 契約
    /// - 後: 作ったことがあり、生きている数は一つ多い (数えられる上限で止まる) @test(sake::guests ownedpop::the_default_host_matches_windows) @kani(user_class_usage)
    ///
    /// 篩型で絞らない: 数はどの値でも (上限で止まる足し算だけ)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Self)]
    pub const fn created(self) -> Usage {
        Usage(if self.0 == 0 { 2 } else { self.0.saturating_add(1) })
    }

    /// 生きているウィンドウが一つ消えた後。
    ///
    /// # 契約
    /// - 後: 生きている数は一つ少ない (0 なら 0)。作ったことがあるかは変えない @test(sake::guests ownedpop::the_default_host_matches_windows) @kani(user_class_usage)
    ///
    /// 篩型で絞らない: 数はどの値でも (下限で止まる引き算だけ)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Self)]
    pub const fn closed(self) -> Usage {
        Usage(if self.0 > 1 { self.0.saturating_sub(1) } else { self.0 })
    }

    /// 生きているウィンドウがあるか。
    ///
    /// # 契約
    /// - 後: 作った数が消えた数より多ければ真 @kani(user_class_usage)
    ///
    /// 篩型で絞らない: 数はどの値でも (比べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> bool)]
    pub const fn alive(self) -> bool {
        self.0 > 1
    }

    /// 一度でも作ったか (IDI_APPLICATION のアイコンのクラスの最初の CreateWindowExA だけが最後のエラーを ERROR_INVALID_HANDLE に
    /// する。guest/ownedpop.golden)。
    ///
    /// # 契約
    /// - 後: 一度でも [`Usage::created`] したなら真 @test(sake::guests ownedpop::the_default_host_matches_windows) @kani(user_class_usage)
    ///
    /// 篩型で絞らない: 数はどの値でも (比べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> bool)]
    pub const fn ever(self) -> bool {
        self.0 != 0
    }
}

#[cfg(kani)]
mod proofs;
