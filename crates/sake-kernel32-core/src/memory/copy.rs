//! 他のプロセスのメモリの関数 (ReadProcessMemory・WriteProcessMemory) の写し方の計算。

use sake_num::{Absent, OrAbsent as _};

/// 一度に写す長さ (guest/othermem.golden の large の done)。
pub const CHUNK: u32 = 0xE000;

/// これより短い一まとまりは、別の置き場へ全て読んでから書く (guest/pagemarks.golden の overlap)。
pub const SMALL: usize = 0x200;

/// 写しの一塊の長さ (同 smear)。
pub const LANE: usize = 16;

/// WriteProcessMemory が始めのページを見て決めること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Writing {
    /// 書けない。写した数の受け取り先には触れない。
    Refused,
    /// そのまま書く。
    Plain,
    /// 書く間だけ PAGE_EXECUTE_READWRITE にする。途中で止まっても成功と答える。
    Opened,
    /// 何も書かずに、写した数 0 で成功する (見張りのある実行のページ)。
    Skipped,
}

/// 権限 `protect` のページから始まる書き込みの扱い。
///
/// # 契約
/// - 後: 書ける権限 (書くまでの写しを含む) なら見張りがあっても [`Writing::Plain`]、実行と読むだけの権限なら [`Writing::Opened`]、それに見張りがあれば [`Writing::Skipped`]、他は [`Writing::Refused`] (guest/othermem.golden の first protection) @kani(writing_by_protection) @test(sake::guests othermem::the_default_host_matches_windows)
///
/// 篩型で絞らない: `PAGE_*` は値の集まりで、範囲で述べる数ではない
#[must_use]
pub const fn writing(protect: u32) -> Writing {
    match (protect & 0xFF, protect & 0x100 != 0) {
        (0x04 | 0x08 | 0x40 | 0x80, _) => Writing::Plain,
        (0x10 | 0x20, false) => Writing::Opened,
        (0x10 | 0x20, true) => Writing::Skipped,
        _ => Writing::Refused,
    }
}

/// 控えの塊の後に残る `rest` バイトから、次に読む長さ。
///
/// # 契約
/// - 後: 64 以上なら 64、16 以上なら 16、他は 0 で、`rest` を超えない @kani(copy_steps_and_whole_copies)
///
/// 篩型で絞らない: 残りはどの値でも (比べるだけ)
#[must_use]
pub const fn step(rest: usize) -> usize {
    match rest {
        64.. => 64,
        16.. => LANE,
        _ => 0,
    }
}

/// `memory` の `at` から `N` バイト。
///
/// # 契約
/// - 後: 範囲の外なら 0 の並び @kani(copy_steps_and_whole_copies)
///
/// 篩型で絞らない: 位置はどの値でも (外なら 0)
fn load<const N: usize>(memory: &[u8], at: usize) -> [u8; N] {
    memory.get(at..).and_then(<[u8]>::first_chunk).copied().absent(Absent::PastEnd, [0; N])
}

/// `memory` の `at` へ `bytes` を置く。
///
/// # 契約
/// - 後: 範囲の中の分だけを置く @kani(copy_steps_and_whole_copies)
/// - 変える: memory
///
/// 篩型で絞らない: 位置はどの値でも (外には置かない)
#[flux_rs::spec(fn(&mut [u8], usize, &[u8]))]
fn store(memory: &mut [u8], at: usize, bytes: &[u8]) {
    for (slot, byte) in memory.iter_mut().skip(at).zip(bytes) {
        *slot = *byte;
    }
}

/// 写し元と写す先の重なり方。
#[derive(Clone, Copy, Debug)]
pub struct Overlap {
    /// 写す先が写し元より後ろへずれた長さ。
    pub ahead: usize,
    /// 写す先の番地の 16 バイトの境からのずれ。
    pub skew: usize,
}

/// `source` を、`ahead` バイト後ろに重なる所へ前から写したときに、写す先に残る並び。`skew` は写す先の番地の 16 で割った余り。
///
/// 写す先を [`LANE`] の境に揃え、一塊を控えながら進む (docs/measured/kernel32.md)。
///
/// # 契約
/// - 前: `source` は [`LANE`] バイト以上 @caller
/// - 後: `source` と同じ長さ。重ならなければ `source` のまま、重なれば書いた後に読む所は写したばかりの内容 @kani(copy_steps_and_whole_copies) @test(far_overlaps_repeat_the_first_bytes) @test(sake::guests pagemarks::the_default_host_matches_windows)
///
/// 篩型で絞らない: 重なりの幅はどの値でも (外は読み書きしない)
#[must_use]
pub fn smeared(source: &[u8], Overlap { ahead, skew }: Overlap) -> Vec<u8> {
    let mut memory = source.to_vec();
    memory.resize(source.len().saturating_add(ahead), 0);
    let mut held: [u8; LANE] = load(&memory, 0);
    // 控えの塊の、写す先の位置 (写し元の位置で数える)。
    let mut at = 0_usize;
    if skew != 0 {
        let aligned = LANE.saturating_sub(skew);
        let next = load(&memory, aligned);
        store(&mut memory, ahead, &held);
        held = next;
        at = aligned;
    }
    loop {
        let next = at.saturating_add(LANE);
        let place = at.saturating_add(ahead);
        match step(source.len().saturating_sub(next)) {
            64 => {
                let [one, two, three, four]: [[u8; LANE]; 4] = [0, 16, 32, 48].map(|offset| load(&memory, next.saturating_add(offset)));
                for (offset, lane) in [(0_usize, held), (16, one), (32, two), (48, three)] {
                    store(&mut memory, place.saturating_add(offset), &lane);
                }
                held = four;
                at = at.saturating_add(64);
            }
            LANE => {
                store(&mut memory, place, &held);
                held = load(&memory, next);
                at = next;
            }
            _ => break,
        }
    }
    if source.len() > at.saturating_add(LANE) {
        let last = source.len().saturating_sub(LANE);
        let tail: [u8; LANE] = load(&memory, last);
        store(&mut memory, last.saturating_add(ahead), &tail);
    }
    store(&mut memory, at.saturating_add(ahead), &held);
    memory.split_off(ahead)
}

/// `size` バイトのうち `done` まで写したときの、次のまとまりの長さ。
///
/// # 契約
/// - 後: 残り (32 ビットで回る) と [`CHUNK`] の小さい方 @test(sake::guests othermem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも (小さい方を取るだけ)
#[must_use]
pub const fn chunk_left(Progress { size, done }: Progress) -> u32 {
    let rest = size.wrapping_sub(done);
    if rest < CHUNK { rest } else { CHUNK }
}

/// 写しの進み。
#[derive(Clone, Copy, Debug)]
pub struct Progress {
    /// 全部の長さ。
    pub size: u32,
    /// 写した長さ。
    pub done: u32,
}

/// 読んだまとまり `bytes` を、写し元 `from` から写す先 `to` へ書くときの内容。
///
/// # 契約
/// - 後: 後ろへ重なる [`SMALL`] バイト以上の写しは [`smeared`]、他はそのまま @test(sake::guests othermem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (差を取るだけ)
#[must_use]
pub fn arranged(bytes: Vec<u8>, Pair { from, to }: Pair) -> Vec<u8> {
    let len = bytes.len();
    let ahead = to.wrapping_sub(from);
    match usize::try_from(ahead) {
        Ok(ahead) if len >= SMALL && 0 < ahead && ahead < len => {
            let [low, ..] = to.to_le_bytes();
            let skew = usize::from(low % 16);
            smeared(&bytes, Overlap { ahead, skew })
        }
        Ok(_) | Err(_) => bytes,
    }
}

/// 写し元と写す先の番地。
#[derive(Clone, Copy, Debug)]
pub struct Pair {
    /// 写し元。
    pub from: u32,
    /// 写す先。
    pub to: u32,
}

/// プロセスのハンドルの権利 `access` で、メモリを問えるか (問う権利か、操作と書く権利の両方)。
///
/// # 契約
/// - 後: 冒頭の規則の真偽 @kani(memory_rights)
///
/// 篩型で絞らない: 権利はどの値でも (ビットを見るだけ)
#[must_use]
pub const fn can_query(access: u32) -> bool {
    const OPERATION: u32 = 0x08;
    const WRITE: u32 = 0x20;
    const QUERY: u32 = 0x1400;
    let both = OPERATION | WRITE;
    access & both == both || access & QUERY != 0
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
