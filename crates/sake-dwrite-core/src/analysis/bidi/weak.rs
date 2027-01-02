//! 一つの階層の並びの、弱い型の規則 (UAX #9 の W1〜W7)。

use super::classes::Class;

/// 並びの型 `kinds` に、並びの初めの向き `start` で W1〜W7 を当てる。後の型は L・R・EN・AN と中立の型だけ。
///
/// # 契約
/// - 後: NSM・AL・ES・ET・CS は残らない @test(tests::only_strong_numbers_and_neutrals_remain) @test(sake::guests dwbdi::the_default_host_matches_windows)
pub fn resolve(kinds: &mut [Class], start: Class) {
    // W1: 重なる印は前の型。
    let mut last = start;
    for kind in kinds.iter_mut() {
        if *kind == Class::Nsm {
            *kind = last;
        }
        last = *kind;
    }
    // W2 と W3: アラビア文字の後の数字はアラビアの数字、アラビア文字は R。
    let mut strong = start;
    for kind in kinds.iter_mut() {
        if matches!(*kind, Class::R | Class::L | Class::Al) {
            strong = *kind;
        } else if *kind == Class::En && strong == Class::Al {
            *kind = Class::An;
        }
        if *kind == Class::Al {
            *kind = Class::R;
        }
    }
    separators(kinds);
    terminators(kinds);
    // W6 と W7: 残りの符号は中立、左の字の後の数字は L。
    let mut strong = start;
    for kind in kinds.iter_mut() {
        if matches!(*kind, Class::Es | Class::Et | Class::Cs) {
            *kind = Class::On;
        } else if matches!(*kind, Class::R | Class::L) {
            strong = *kind;
        } else if *kind == Class::En && strong == Class::L {
            *kind = Class::L;
        }
    }
}

/// W4: 数字の間の一つの区切りは数字。
fn separators(kinds: &mut [Class]) {
    for at in 1..kinds.len().saturating_sub(1) {
        let (Some(&before), Some(&own), Some(&after)) = (kinds.get(at.saturating_sub(1)), kinds.get(at), kinds.get(at.saturating_add(1))) else { continue };
        let plus = own == Class::Es && before == Class::En && after == Class::En;
        let comma = own == Class::Cs && before == after && matches!(before, Class::En | Class::An);
        if !plus && !comma {
            continue;
        }
        if let Some(kind) = kinds.get_mut(at) {
            *kind = before;
        }
    }
}

/// W5: 数字に隣り合う単位の並びは数字。
fn terminators(kinds: &mut [Class]) {
    let mut before = None;
    let mut rest = kinds;
    while let Some((&first, _)) = rest.split_first() {
        let run = if first == Class::Et { rest.iter().take_while(|kind| **kind == Class::Et).count() } else { 1 };
        let Some((run, after)) = rest.split_at_mut_checked(run) else { return };
        if first == Class::Et && (before == Some(Class::En) || after.first() == Some(&Class::En)) {
            run.fill(Class::En);
        }
        before = run.last().copied();
        rest = after;
    }
}

#[cfg(test)]
mod tests;
