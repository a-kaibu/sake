//! 複数の対象の待ち (WaitForMultipleObjects) の、対象の並びの扱い。合図の型と mutex の鍵の型は呼び出し側が持つ。Windows 実機との
//! 照合は sake の guest/waitmany.c の縦断試験。

use super::mutex::Taken;
use sake_save::Save;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 一度に待てる対象の数の上限 (MAXIMUM_WAIT_OBJECTS)。
pub const MOST: u32 = 64;

/// 合図で待つ一つの対象。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Target<Object, Key> {
    /// 合図。
    #[save(1)]
    pub object: Object,
    /// 呼び出しの並びでの位置 (0 から)。
    #[save(2)]
    pub index: u32,
    /// 合図を取れば持ち主になる mutex。
    #[save(3)]
    pub mutex: Option<Key>,
}

/// 待ちの中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Wait<Object, Key> {
    /// 合図を待つ対象 (同じ合図は最も前の一つだけ)。
    #[save(1)]
    pub targets: Vec<Target<Object, Key>>,
    /// 「全て」の待ちの、自分が持っている mutex (済めば持った数を重ねる)。
    #[save(2)]
    pub owned: Vec<Key>,
}

/// 自分が持っている mutex。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Mine<Key> {
    /// mutex。
    #[save(1)]
    pub key: Key,
    /// 呼び出しの並びでの位置 (0 から)。
    #[save(2)]
    pub index: u32,
}

/// 「どれか」の待ちの分け方。
#[derive(Debug, PartialEq, Eq)]
pub struct Any<Object, Key> {
    /// 合図を見る対象。自分が持っている mutex があれば、それより前のものだけ。
    pub waiting: Wait<Object, Key>,
    /// 最も前の、自分が持っている mutex。合図を見る対象がどれもシグナルでなければ、これを取る。
    pub held: Option<Mine<Key>>,
}

/// 対象の数 `count` が待てる数か。
///
/// # 契約
/// - 後: 1 から 64 なら真 @kani(wait_counts_one_to_sixty_four) @test(counts_and_places)
#[flux_rs::sig(fn(count: u32) -> bool[count >= 1 && count <= 64])]
#[must_use]
pub const fn countable(count: u32) -> bool {
    count >= 1 && count <= MOST
}

/// 位置 `index` の対象を取った答え。
///
/// # 契約
/// - 拒む: 和が 32 ビットを超えれば `None`
/// - 後: WAIT_OBJECT_0 か WAIT_ABANDONED に `index` を足した値 @kani(wait_values_keep_the_place) @test(counts_and_places)
#[must_use]
pub const fn placed(taken: Taken, index: u32) -> Option<u32> {
    let base: u32 = match taken {
        Taken::Released => 0,
        Taken::Abandoned => 0x80,
    };
    base.checked_add(index)
}

/// 同じ合図の対象が二度あるか。
///
/// # 契約
/// - 後: 二度あれば真 @test(plans_match_the_slow_reading)
pub fn repeated<Object: PartialEq + Copy, Key>(targets: &[Target<Object, Key>]) -> bool {
    targets.iter().enumerate().any(|(place, target)| targets.iter().take(place).any(|earlier| earlier.object == target.object))
}

/// 「どれか」の待ちを分ける。`held` は呼んだスレッドがその mutex を持っているか。自分が持っている mutex はシグナルなので、
/// それより後の対象は見ない。
///
/// # 契約
/// - 拒む: `held` の失敗 (そこまでの対象しか尋ねない)
/// - 後: 持っている mutex の最も前の位置より前の対象を、同じ合図は最も前の一つだけ残したものと、その mutex @test(plans_match_the_slow_reading)
pub fn any<Object: PartialEq + Copy, Key: Copy, E>(found: &[Target<Object, Key>], mut held: impl FnMut(Key) -> Result<bool, E>) -> Result<Any<Object, Key>, E> {
    let mut targets: Vec<Target<Object, Key>> = Vec::new();
    let mut mine = None;
    for target in found {
        if let Some(key) = target.mutex
            && held(key)?
        {
            mine = Some(Mine { key, index: target.index });
            break;
        }
        if !targets.iter().any(|earlier| earlier.object == target.object) {
            targets.push(*target);
        }
    }
    Ok(Any { waiting: Wait { targets, owned: Vec::new() }, held: mine })
}

/// 「全て」の待ちを分ける。自分が持っている mutex はいつもシグナルなので、残りが揃ってから持った数を重ねる。
///
/// # 契約
/// - 拒む: `held` の失敗 (そこまでの対象しか尋ねない)
/// - 前: 同じ合図は二度無い ([`repeated`] が偽) @caller
/// - 後: 持っている mutex と、残りの対象。どちらも呼び出しの順 @test(plans_match_the_slow_reading)
pub fn every<Object: Copy, Key: Copy, E>(found: &[Target<Object, Key>], mut held: impl FnMut(Key) -> Result<bool, E>) -> Result<Wait<Object, Key>, E> {
    let mut targets: Vec<Target<Object, Key>> = Vec::new();
    let mut owned = Vec::new();
    let mut place = 0;
    while let Some(&target) = found.get(place) {
        place = place.saturating_add(1);
        let mine = match target.mutex {
            Some(key) => held(key)?,
            None => false,
        };
        if mine {
            owned.extend(target.mutex);
        } else {
            targets.push(target);
        }
    }
    Ok(Wait { targets, owned })
}
