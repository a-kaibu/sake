//! 無名の所に付けた名前 (`PR_SET_VMA_ANON_NAME`)。

use std::ops::Range;
use std::sync::Arc;

use sake_ordered::BTreeMap;

/// 名前の終わりの 0 を含めた長さの上限 (`ANON_VMA_NAME_MAX_LEN`)。
pub const NAME_LIMIT: usize = 80;

/// 無名の所の名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnonName(Arc<[u8]>);

impl AnonName {
    /// `bytes` (終わりの 0 を含まない) の名前。表示できる ASCII で、`\ ` $ [ ]` を含まず、上限より短いものだけ。
    ///
    /// # 契約
    /// - 後: 名前は `bytes` のまま @test(sake-linux-core maps::names::tests::only_plain_names_are_accepted)
    #[must_use]
    pub fn new(bytes: &[u8]) -> Option<AnonName> {
        let plain = |byte: &u8| matches!(byte, 0x20..=0x7e) && !b"\\`$[]".contains(byte);
        (bytes.len() < NAME_LIMIT && bytes.iter().all(plain)).then(|| AnonName(bytes.into()))
    }

    /// 名前のバイト。
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
}

/// 名前を付けた範囲の表。先頭の番地の昇順で、重ならず、隣り合う同じ名前は一つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Names {
    ranges: BTreeMap<u64, (u64, AnonName)>,
}

impl Names {
    /// `range` の名前を `name` に替える (`None` は外す)。外の番地は前のまま。
    pub(super) fn set(&mut self, range: &Range<u64>, name: Option<AnonName>) {
        if range.start >= range.end {
            return;
        }
        let mut cut = Vec::new();
        for (&start, (end, held)) in self.ranges.range(..range.end) {
            if *end > range.start {
                cut.push((start, *end, held.clone()));
            }
        }
        for (start, end, held) in cut {
            self.ranges.remove(&start);
            if start < range.start {
                self.ranges.insert(start, (range.start, held.clone()));
            }
            if range.end < end {
                self.ranges.insert(range.end, (end, held));
            }
        }
        let Some(name) = name else { return };
        let (mut start, mut end) = (range.start, range.end);
        let below = self.ranges.range(..range.start).next_back().filter(|(_, (to, held))| *to == range.start && *held == name).map(|(&from, _)| from);
        if let Some(from) = below {
            self.ranges.remove(&from);
            start = from;
        }
        if let Some((to, _)) = self.ranges.get(&range.end).filter(|(_, held)| *held == name).cloned() {
            self.ranges.remove(&range.end);
            end = to;
        }
        self.ranges.insert(start, (end, name));
    }

    /// `range` を名前の境で分けた、範囲とその名前。
    pub(super) fn split(&self, range: &Range<u64>) -> Vec<(Range<u64>, Option<AnonName>)> {
        let mut pieces = Vec::new();
        let mut at = range.start;
        for (&start, (end, name)) in self.ranges.range(..range.end) {
            if *end <= at {
                continue;
            }
            if start > at {
                pieces.push((at..start, None));
                at = start;
            }
            let to = (*end).min(range.end);
            pieces.push((at..to, Some(name.clone())));
            at = to;
        }
        if at < range.end {
            pieces.push((at..range.end, None));
        }
        pieces
    }
}

#[cfg(test)]
mod tests;
