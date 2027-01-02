//! `/proc/<番号>/maps`: ファイルを写した範囲の覚えと、一行の書式。

use std::ops::Range;

use sake_ordered::BTreeMap;

mod names;
#[cfg(test)]
mod tests;

pub use self::names::{AnonName, NAME_LIMIT};

/// 写したファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Backing {
    /// ファイルの層が覚えた、写したファイルの番号。
    pub file: u32,
    /// 範囲の先頭に当たる、ファイルの中の位置。
    pub offset: u64,
}

/// 範囲の一続きと、そこに写したファイル。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// 番地の範囲 (終わりは含まない)。
    pub range: Range<u64>,
    /// 写したファイル (無名の所なら無い)。
    pub backing: Option<Backing>,
    /// 付けた名前。
    pub name: Option<AnonName>,
}

/// ファイルを写した範囲と、名前を付けた範囲の表。先頭の番地の昇順で、重ならない。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Backings {
    /// 先頭の番地ごとの、終わりと写したファイル。
    ranges: BTreeMap<u64, (u64, Backing)>,
    names: names::Names,
}

impl Backings {
    /// `range` に写したファイルと名前を忘れる。一部だけなら、残りは覚えたままにする。
    ///
    /// # 契約
    /// - 後: `range` の番地は無名で、外の番地は前のまま @test(sake-linux-core maps::tests::backings_match_a_table_of_every_address)
    pub fn clear(&mut self, range: &Range<u64>) {
        self.names.set(range, None);
        let mut cut = Vec::new();
        for (&start, &(end, backing)) in self.ranges.range(..range.end) {
            if end > range.start {
                cut.push((start, end, backing));
            }
        }
        for (start, end, backing) in cut {
            self.ranges.remove(&start);
            if start < range.start {
                self.ranges.insert(start, (range.start, backing));
            }
            if range.end < end {
                let offset = backing.offset.saturating_add(range.end.saturating_sub(start));
                self.ranges.insert(range.end, (end, Backing { offset, ..backing }));
            }
        }
    }

    /// `range` に `backing` を写した。`range` にあったものは忘れる。
    ///
    /// # 契約
    /// - 後: `range` の番地は `backing` を写した所で、外の番地は前のまま @test(sake-linux-core maps::tests::backings_match_a_table_of_every_address)
    pub fn set(&mut self, range: &Range<u64>, backing: Backing) {
        if range.start >= range.end {
            return;
        }
        self.clear(range);
        self.ranges.insert(range.start, (range.end, backing));
    }

    /// 覚えている、写したファイルの番号。
    ///
    /// # 契約
    /// - 後: どこかの番地に写している番号の全て @test(sake-linux-core maps::tests::backings_match_a_table_of_every_address)
    pub fn files(&self) -> impl Iterator<Item = u32> + '_ {
        self.ranges.values().map(|&(_, backing)| backing.file)
    }

    /// `range` の名前を `name` に替える (`None` は外す)。
    ///
    /// # 契約
    /// - 後: `range` の番地は `name` で、外の番地は前のまま @test(sake-linux-core maps::names::tests::names_match_a_table_of_every_address)
    pub fn name(&mut self, range: &Range<u64>, name: Option<AnonName>) {
        self.names.set(range, name);
    }

    /// `range` 全体の名前の様子。
    ///
    /// # 契約
    /// - 後: 名前の境をまたぐ範囲は `Mixed` @test(sake-linux-core maps::tests::a_range_has_one_name_or_none)
    #[must_use]
    pub fn naming(&self, range: &Range<u64>) -> Naming {
        match self.names.split(range).as_slice() {
            [] => Naming::Uniform(None),
            [(_, name)] => Naming::Uniform(name.clone()),
            [_, _, ..] => Naming::Mixed,
        }
    }

    /// `range` を、写したファイルと名前の境で分ける。
    ///
    /// # 契約
    /// - 後: 返す範囲は `range` を隙間なく順に覆い、それぞれの位置は範囲の先頭に当たる @test(sake-linux-core maps::tests::backings_match_a_table_of_every_address)
    #[must_use]
    pub fn split(&self, range: &Range<u64>) -> Vec<Piece> {
        let mut pieces = Vec::new();
        for (named, name) in self.names.split(range) {
            for (range, backing) in self.split_files(&named) {
                pieces.push(Piece { range, backing, name: name.clone() });
            }
        }
        pieces
    }

    /// `range` を、写したファイルの境で分ける。
    fn split_files(&self, range: &Range<u64>) -> Vec<(Range<u64>, Option<Backing>)> {
        let mut pieces = Vec::new();
        let mut at = range.start;
        for (&start, &(end, backing)) in self.ranges.range(..range.end) {
            if end <= at {
                continue;
            }
            if start > at {
                pieces.push((at..start, None));
                at = start;
            }
            let offset = backing.offset.saturating_add(at.saturating_sub(start));
            let to = end.min(range.end);
            pieces.push((at..to, Some(Backing { offset, ..backing })));
            at = to;
        }
        if at < range.end {
            pieces.push((at..range.end, None));
        }
        pieces
    }
}

/// 範囲の名前の様子。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Naming {
    /// 全体が同じ名前 (無いのも一つ)。
    Uniform(Option<AnonName>),
    /// 名前の境をまたぐ。
    Mixed,
}

/// 範囲の権限。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rights {
    /// 読める。
    pub read: bool,
    /// 書ける。
    pub write: bool,
    /// 実行できる。
    pub execute: bool,
    /// 写したプロセスと内容を分け合う。
    pub shared: bool,
}

/// 名前の欄までの幅 (`show_map_vma` の `seq_setwidth`。64 ビットのカーネル)。
const NAME_COLUMN: usize = 25 + 8 * 6 - 1;

/// maps の一行の中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line<'a> {
    /// 番地の範囲。
    pub range: Range<u64>,
    /// 権限。
    pub rights: Rights,
    /// ファイルの中の位置 (無名なら 0)。
    pub offset: u64,
    /// ファイルのある装置の番号 (0 の組の中の番号)。
    pub device: u32,
    /// ファイルの番号 (無名なら 0)。
    pub inode: u64,
    /// 名前 (無名の所は空)。
    pub name: &'a [u8],
}

impl Line<'_> {
    /// Linux の書く一行。
    ///
    /// # 契約
    /// - 後: 番地・権限・位置・装置・番号を空白で区切り、名前があれば決まった列から書く @test(processes_behave_like_linux)
    #[must_use]
    pub fn text(&self) -> Vec<u8> {
        let Line { range, rights: Rights { read, write, execute, shared }, offset, device, inode, name } = self;
        let flag = |set: bool, letter: char| if set { letter } else { '-' };
        let mut line = format!("{:08x}-{:08x} {}{}{}{} {offset:08x} 00:{device:02x} {inode} ", range.start, range.end, flag(*read, 'r'), flag(*write, 'w'), flag(*execute, 'x'), if *shared { 's' } else { 'p' }).into_bytes();
        if !name.is_empty() {
            line.resize(line.len().max(NAME_COLUMN), b' ');
            line.push(b' ');
            // (改行は、行の区切りと紛れないように 8 進で書く)
            for byte in *name {
                if *byte == b'\n' {
                    line.extend_from_slice(b"\\012");
                } else {
                    line.push(*byte);
                }
            }
        }
        line.push(b'\n');
        line
    }
}
