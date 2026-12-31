//! 項目を足す・読む・書くメッセージの欄の確かめと、LVM_SETITEMSTATE の組 (Windows 実機 guest/listview.golden)。

#[cfg(test)]
mod tests;

use super::{Mask, Plan, Target, Wanted, set_state};
use crate::cases::User32Case;

const LVIF_TEXT: u32 = 0x0001;
const LVIF_IMAGE: u32 = 0x0002;
const LVIF_PARAM: u32 = 0x0004;
const LVIF_STATE: u32 = 0x0008;

/// LVITEMA の mask と副項目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fields {
    /// LVIF_*。
    pub mask: u32,
    /// 副項目。
    pub subitem: u32,
}

/// LVM_INSERTITEM の欄を確かめる。
///
/// # 契約
/// - 拒む: 文字の無いもの、文字・値・状態の他の欄、副項目は `ListItemForm` @test(the_fields_of_each_request_are_checked)
pub const fn insertable(Fields { mask, subitem }: Fields) -> Result<(), User32Case> {
    if mask & LVIF_TEXT == 0 || mask & !(LVIF_TEXT | LVIF_IMAGE | LVIF_PARAM | LVIF_STATE) != 0 || subitem != 0 {
        return Err(User32Case::ListItemForm);
    }
    Ok(())
}

/// LVM_SETITEM の欄を確かめる。
///
/// # 契約
/// - 拒む: 欄の無いもの、文字と値の他の欄、副項目の値は `ListItemForm` @test(the_fields_of_each_request_are_checked)
pub const fn settable(Fields { mask, subitem }: Fields) -> Result<(), User32Case> {
    if mask == 0 || mask & !(LVIF_TEXT | LVIF_IMAGE | LVIF_PARAM) != 0 || (subitem != 0 && mask != LVIF_TEXT) {
        return Err(User32Case::ListItemForm);
    }
    Ok(())
}

/// LVM_GETITEM の欄を確かめる。
///
/// # 契約
/// - 拒む: 文字・値・状態の他の欄は `ListItemForm` @test(the_fields_of_each_request_are_checked)
pub const fn readable(mask: u32) -> Result<(), User32Case> {
    if mask & !(LVIF_TEXT | LVIF_IMAGE | LVIF_PARAM | LVIF_STATE) != 0 {
        return Err(User32Case::ListItemForm);
    }
    Ok(())
}

/// LVM_SETITEMSTATE の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stated {
    /// 親に尋ねる組と、拒まれたら呼び出しを FALSE にするか。
    pub plans: Vec<(Plan, bool)>,
    /// 呼び出しの答え (拒まれなければ)。
    pub answer: u32,
}

/// 番号 `index` (-1 は全て) の項目の状態を `wanted` にする組。無い項目は `None` (FALSE)。
///
/// # 契約
/// - 拒む: 持っていない状態の欄と、[`set_state`] の拒むものは `ListItemForm`
/// - 後: 呼び出しが FALSE になるのは、相手の項目の変更を親が拒んだときだけ (他の項目の選びを外すのを拒んでも、全ての項目の変更の
///   一つを拒んでも TRUE)。一つしか選べない一覧の全ての選びは答え 0 @test(only_the_target_counts)
pub fn state_change(states: &[u32], index: u32, wanted: Wanted, single: bool) -> Result<Option<Stated>, User32Case> {
    if !wanted.held() {
        return Err(User32Case::ListItemForm);
    }
    let present = usize::try_from(index).is_ok_and(|at| at < states.len());
    let target = match index {
        u32::MAX => Target::All,
        _ if present => Target::One(index),
        _ => return Ok(None),
    };
    let plans = set_state(states, target, wanted, single).ok_or(User32Case::ListItemForm)?;
    let nothing = single && target == Target::All && wanted.selects();
    let plans = plans.into_iter().map(|plan| (plan, target == Target::One(plan.target.item))).collect();
    Ok(Some(Stated { plans, answer: u32::from(!nothing) }))
}

/// 足した項目に持たせる状態 (持たせなければ `None`)。
///
/// # 契約
/// - 拒む: 持っていない状態の欄は `ListItemForm`
/// - 後: `mask` に LVIF_STATE があって状態の欄が 0 でなければ、その欄 @test(an_insert_takes_only_held_state)
pub const fn initial_state(mask: u32, Wanted { mask: bits_mask, bits }: Wanted) -> Result<Option<Wanted>, User32Case> {
    if mask & LVIF_STATE == 0 || Mask(bits_mask).of(bits) == 0 {
        return Ok(None);
    }
    let wanted = Wanted { mask: bits_mask, bits };
    if !wanted.held() {
        return Err(User32Case::ListItemForm);
    }
    Ok(Some(wanted))
}
