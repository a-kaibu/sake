//! 範囲の書式を変える方法。参照の足し引きは [`crate::touching`] で頼む。

use sake_winapi::args::ComObject;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::calls::{Layouts, layout, not_object};
use super::grips::{Grip, gripped};
use super::state::Style;
use crate::spans::{Extent, Requested};
use crate::touching::{Finish, Lent, Plan, Touch};

pub mod calls;
#[cfg(test)]
mod tests;

/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

impl<'a> Lent<'a> for Layouts<'a> {
    fn guest(&mut self) -> &mut Guest<'a> {
        &mut self.guest
    }
}

/// 書式の範囲の参照が `before` から `after` に変わるときの足し引き: 集まりを足し、集まりを減らし、ゲストの AddRef、Release の順。
///
/// # 契約
/// - 後: 増えた参照は足す頼みに、無くなった参照は減らす頼みになり、同じものは何も頼まない @test(tests::only_the_difference_is_asked) @test(sake::guests dwlayheld::the_default_host_matches_windows)
#[must_use]
pub fn differences(before: &[Grip], after: &[Grip]) -> Vec<Touch> {
    let (gained, lost) = (super::grips::gained(before, after), super::grips::gained(after, before));
    let mut touches = Vec::new();
    for grip in &gained {
        if let Grip::Collection(collection) = grip {
            touches.push(Touch::Hold(*collection));
        }
    }
    for grip in &lost {
        if let Grip::Collection(collection) = grip {
            touches.push(Touch::Let(*collection));
        }
    }
    for grip in &gained {
        if let Grip::Guest(object) = grip {
            touches.push(Touch::AddRef(*object));
        }
    }
    for grip in &lost {
        if let Grip::Guest(object) = grip {
            touches.push(Touch::Release(*object));
        }
    }
    touches
}

/// レイアウト `this` の範囲 `words` の書式を `change` で変える。`accepted` は値を受けるか。
///
/// # 契約
/// - 拒む: レイアウトでないポインタは扱わない使い方
/// - 後: 受けない値と、初めと長さの和が 32 ビットに収まらない範囲は E_INVALIDARG。他は範囲の書式だけを変え、参照の差を頼んで S_OK。文字列の外の範囲も受ける @test(tests::the_references_follow_the_styles) @test(sake::guests dwrange::the_default_host_matches_windows)
pub(crate) fn styled(layouts: &mut Layouts<'_>, this: ComObject, [first, length]: [u32; 2], accepted: bool, change: impl Fn(&mut Style)) -> Result<Plan, Halt> {
    layout(layouts, this)?;
    let Some(extent) = Extent::new(Requested { first, length }).filter(|_| accepted) else { return Ok(Plan::answer(E_INVALIDARG)) };
    let layout = layouts.table.layout_mut(this).ok_or_else(not_object)?;
    let before = gripped(layout);
    layout.parted |= layout.styles.change(extent, change);
    let after = gripped(layout);
    Ok(Plan::new(differences(&before, &after), Finish::Answer(S_OK)))
}
