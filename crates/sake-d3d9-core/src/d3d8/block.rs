//! 状態の塊の覚える値と、取り直し・適用の計算。
//!
//! 記録した塊は触った状態だけを、種類で作った塊は種類の覆う状態だけを戻す (guest/d3d8state.golden)。

use sake_save::Save;
use std::collections::BTreeMap;

use super::state::{State, Values};
use crate::common::Scope;

/// 一つの塊。
#[derive(Debug, Save)]
pub struct Block {
    /// 覆う状態。
    #[save(1)]
    scope: Scope,
    /// 覚えた値。
    #[save(2)]
    pub values: Values,
}

/// `used` に無い、`first` から `step` ずつの最も小さい番号。
///
/// # 契約
/// - 拒む: 番号が尽きれば `None`
/// - 後: 空いている最も小さい番号 @test(sake::guests d3d8state::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[must_use]
pub fn lowest_free<T>(used: &BTreeMap<u32, T>, first: u32, step: u32) -> Option<u32> {
    let mut candidate = first;
    while used.contains_key(&candidate) {
        candidate = candidate.checked_add(step)?;
    }
    Some(candidate)
}

/// 記録した塊 `values` の番号の、状態 `state` での今の値。
///
/// # 契約
/// - 後: `values` の番号ごとの今の値。値の無い番号は抜ける @test(sake::guests d3d8state::the_default_host_matches_windows)
fn recorded(values: &Values, state: &State) -> Values {
    let mut now = Values::new();
    for key in values.keys() {
        if let Some(words) = state.value(*key) {
            now.insert(*key, words.to_vec());
        }
    }
    now
}

/// 種類 `kind` の塊が覚える、状態 `state` の今の値。
///
/// # 契約
/// - 後: 据えた番号のうち、種類の覆う番号の今の値 @test(sake::guests d3d8state::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (無い種類は何も覆わない)
fn covered(kind: u32, state: &State) -> Values {
    let mut now = Values::new();
    for (key, words) in &state.values {
        if key.covered(kind) {
            now.insert(*key, words.clone());
        }
    }
    now
}

impl Block {
    /// 状態 `state` から作る、種類 `kind` の塊。
    ///
    /// # 契約
    /// - 後: 種類の覆う据えた番号の今の値を覚えた塊 @test(sake::guests d3d8state::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 種類はどの値でも (知らない種類は何も覆わない)
    #[must_use]
    pub fn new(kind: u32, state: &State) -> Self {
        Block { scope: Scope::Kind(kind), values: covered(kind, state) }
    }

    /// 記録した値 `values` の塊。
    ///
    /// # 契約
    /// - 後: 記録で触った状態だけを覆う塊 @test(sake::guests d3d8state::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (覚えるだけ)
    #[must_use]
    pub const fn recorded(values: Values) -> Self {
        Block { scope: Scope::Recorded, values }
    }

    /// 種類で作った塊なら、その種類。
    ///
    /// # 契約
    /// - 拒む: 記録した塊なら `None`
    /// - 後: 作った時の種類 @test(sake::guests d3d8state::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない (覚えた種類を返すだけ)
    #[must_use]
    pub const fn kind(&self) -> Option<u32> {
        match self.scope {
            Scope::Kind(kind) => Some(kind),
            Scope::Recorded => None,
        }
    }

    /// 状態 `state` の今の値で覚え直した値。
    ///
    /// # 契約
    /// - 後: 記録した塊なら覚えている番号の、種類の塊なら種類の覆う据えた番号の、今の値 @test(sake::guests d3d8state::the_default_host_matches_windows)
    #[must_use]
    pub fn captured(&self, state: &State) -> Values {
        match self.scope {
            Scope::Recorded => recorded(&self.values, state),
            Scope::Kind(kind) => covered(kind, state),
        }
    }

    /// 塊を、状態が `now` の装置に当てると据える値。
    ///
    /// # 契約
    /// - 後: 覚えた値と、種類の塊が覆うが作ったときには据えていなかった番号の初めの値 @test(sake::guests d3d8state::the_default_host_matches_windows) @test(tests::applying_brings_back_what_was_captured)
    #[must_use]
    pub fn applied(&self, now: &State) -> Values {
        let mut values = self.values.clone();
        if let Scope::Kind(kind) = self.scope {
            for key in now.values.keys() {
                if let (true, false, Some(words)) = (key.covered(kind), self.values.contains_key(key), key.initial()) {
                    values.insert(*key, words.to_vec());
                }
            }
        }
        values
    }
}

#[cfg(test)]
mod tests;
