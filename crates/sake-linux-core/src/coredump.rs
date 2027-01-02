//! `/proc/<番号>/coredump_filter`: コアに書く範囲の選び方。プロセスごとに持ち、写した子が継ぎ、実行するファイルを入れ替えても残る。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use crate::errno::Errno;
use crate::userns::table::Fork;

#[cfg(test)]
mod tests;

/// 書き込みで読む長さの上限。後ろは読まずに、書けた長さに数える。
pub const READ: usize = 34;

/// 意味のあるビット (`MMF_DUMP_FILTER_BITS` は 9)。
const BITS: u32 = 0x1ff;

/// コアに書く範囲の選び方のビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoreFilter(u32);

impl Default for CoreFilter {
    /// Linux の始めの値: 無名の自分だけのページと分け合うページ、大きなページの自分だけのもの、ELF の頭。
    fn default() -> Self {
        CoreFilter(0x33)
    }
}

impl CoreFilter {
    /// 書き込まれた `bytes` の指す選び方。読み方は `kstrtouint` (基数は自動、末尾の改行は一つまで)。
    ///
    /// # 契約
    /// - 拒む: 数でなければ EINVAL、32 ビットに収まらなければ ERANGE
    /// - 後: 意味のあるビットだけを残す @test(sake-linux-core coredump::tests::numbers_are_read_like_kstrtouint)
    pub fn written(bytes: &[u8]) -> Result<CoreFilter, Errno> {
        let read = bytes.get(..READ).absent(Absent::PastEnd, bytes);
        let text = read.split(|&byte| byte == 0).next().absent(Absent::Empty, read);
        let text = text.strip_suffix(b"\n").absent(Absent::Omitted, text);
        let text = text.strip_prefix(b"+").absent(Absent::Omitted, text);
        let prefixed = text.strip_prefix(b"0x").or_else(|| text.strip_prefix(b"0X"));
        let hexadecimal = prefixed.filter(|rest| rest.first().is_some_and(u8::is_ascii_hexdigit));
        let (radix, digits) = if let Some(rest) = hexadecimal {
            (16, rest)
        } else if text.starts_with(b"0") {
            (8, text)
        } else {
            (10, text)
        };
        if digits.is_empty() {
            return Err(Errno::Invalid);
        }
        let mut value = 0_u32;
        let mut overflowed = false;
        for &byte in digits {
            let digit = char::from(byte).to_digit(radix).ok_or(Errno::Invalid)?;
            match value.checked_mul(radix).and_then(|shifted| shifted.checked_add(digit)) {
                Some(next) => value = next,
                None => overflowed = true,
            }
        }
        if overflowed {
            return Err(Errno::Range);
        }
        Ok(CoreFilter(value & BITS))
    }

    /// 読むと見える内容。
    ///
    /// # 契約
    /// - 後: 8 桁の 16 進と改行 @test(sake-linux-core coredump::tests::a_filter_reads_back_what_was_written)
    #[must_use]
    pub fn listed(self) -> Vec<u8> {
        format!("{:08x}\n", self.0).into_bytes()
    }
}

/// 全てのプロセスの選び方。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CoreFilters {
    /// 始めの値と違うものと、終わったプロセス (`None`)。
    held: BTreeMap<u32, Option<CoreFilter>>,
}

impl CoreFilters {
    /// プロセス `process` の選び方。終わったプロセスには無い。
    ///
    /// # 契約
    /// - 後: 写した親か、最後に決めた値 @test(sake-linux-core coredump::tests::filters_follow_a_model)
    #[must_use]
    pub fn of(&self, process: u32) -> Option<CoreFilter> {
        self.held.get(&process).copied().absent(Absent::NotFound, Some(CoreFilter::default()))
    }

    /// プロセス `process` の選び方を決める。
    ///
    /// # 契約
    /// - 拒む: 終わったプロセスは ESRCH
    /// - 後: 次に読むとこの値 @test(sake-linux-core coredump::tests::filters_follow_a_model)
    pub fn set(&mut self, process: u32, filter: CoreFilter) -> Result<(), Errno> {
        if self.of(process).is_none() {
            return Err(Errno::NoProcess);
        }
        self.held.insert(process, Some(filter));
        Ok(())
    }

    /// `parent` を写した `child` は、親の選び方を持つ。
    ///
    /// # 契約
    /// - 後: `child` の値は親と同じ。番号を使い直しても前の値は残らない @test(sake-linux-core coredump::tests::filters_follow_a_model)
    pub fn fork(&mut self, Fork { parent, child }: Fork) {
        match self.held.get(&parent).copied() {
            Some(held) => self.held.insert(child, held),
            None => self.held.remove(&child),
        };
    }

    /// プロセス `process` が終わった。
    ///
    /// # 契約
    /// - 後: 値は無い @test(sake-linux-core coredump::tests::filters_follow_a_model)
    pub fn end(&mut self, process: u32) {
        self.held.insert(process, None);
    }
}
