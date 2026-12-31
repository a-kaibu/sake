//! ウィンドウクラスの名前の見える範囲 (CS_GLOBALCLASS): どの登録がどのモジュールから引け、どれと重なるか。
//!
//! 全て Windows 実機の guest/globalclass.golden。

#[cfg(test)]
mod tests;

use sake_ordered::BTreeMap;

use crate::classes::Class;

/// 同じ名前の登録の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Registration {
    /// 登録したモジュール。
    pub instance: u32,
    /// CS_GLOBALCLASS の登録か。
    pub global: bool,
}

/// モジュールから引けるときの順。小さいものが先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    /// そのモジュールの、全体でない登録。
    Local,
    /// どのモジュールからも見える全体の登録。
    Global,
}

impl Registration {
    /// モジュール `asking` から引くときの順。引けなければ `None`。
    #[must_use]
    pub const fn rank(self, asking: u32) -> Option<Rank> {
        if self.global {
            Some(Rank::Global)
        } else if self.instance == asking {
            Some(Rank::Local)
        } else {
            None
        }
    }

    /// この登録があるとき、同じ名前の `new` の登録が ERROR_CLASS_ALREADY_EXISTS になるか。全体の登録は全体の登録と、同じ
    /// モジュールの全体でない登録と重なる。全体でない登録は同じモジュールの全体でない登録とだけ重なる。
    #[must_use]
    pub const fn blocks(self, new: Self) -> bool {
        if new.global {
            self.global || self.instance == new.instance
        } else {
            !self.global && self.instance == new.instance
        }
    }
}

/// 同じ名前の登録 `candidates` (登録とアトム) から、モジュール `asking` が引くもののアトム。
#[must_use]
pub fn found(candidates: &[(Registration, u16)], asking: u32) -> Option<u16> {
    let mut best: Option<(Rank, u16)> = None;
    for &(registration, atom) in candidates {
        if let Some(rank) = registration.rank(asking)
            && best.is_none_or(|(old, _)| rank < old)
        {
            best = Some((rank, atom));
        }
    }
    best.map(|(_, atom)| atom)
}

/// 登録したクラス `classes` (アトムの順) から、名前 `key` (大文字) をモジュール `asking` が引くもののアトム。
///
/// # 契約
/// - 拒む: その名前とモジュールのクラスが無ければ `None`
/// - 後: そのモジュールの全体でないクラス、無ければ全体のクラスのアトム @test(a_named_class_is_found_for_its_module)
#[must_use]
pub fn named(classes: &BTreeMap<u16, Class>, key: &[u8], asking: u32) -> Option<u16> {
    let mut candidates = Vec::new();
    for class in classes.values() {
        if *class.key == *key {
            candidates.push((class.registration(), class.atom));
        }
    }
    found(&candidates, asking)
}

/// アトム `atom` のクラスがモジュール `asking` から引けるならそのアトム。
///
/// # 契約
/// - 拒む: アトムのクラスが無いか引けなければ `None`
/// - 後: クラスのアトム @test(a_named_class_is_found_for_its_module)
#[must_use]
pub fn atomic(classes: &BTreeMap<u16, Class>, atom: u16, asking: u32) -> Option<u16> {
    classes.get(&atom).filter(|class| class.registration().rank(asking).is_some()).map(|class| class.atom)
}
