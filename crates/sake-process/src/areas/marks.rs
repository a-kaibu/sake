//! 範囲の、`mmap` と `madvise` の指定と、量を数えたかの記録 (Linux の `vm_flags` のうち、番地の使い方に付くもの)。

use std::ops::Range;
use kome::Access;

use super::{Area, Areas, Kind};

/// 読み方の予告。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reading {
    /// 指定が無い。
    #[default]
    Plain,
    /// 順に読む (`MADV_SEQUENTIAL`)。
    Sequential,
    /// ばらばらに読む (`MADV_RANDOM`)。
    Random,
}

/// 大きなページの指定。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HugePages {
    /// 指定が無い。
    #[default]
    Plain,
    /// 使ってほしい (`MADV_HUGEPAGE`)。
    Wanted,
    /// 使わない (`MADV_NOHUGEPAGE`・`MAP_STACK`)。
    Unwanted,
}

/// コアに書くか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dumping {
    /// 書く。
    #[default]
    Kept,
    /// 書かない (`MADV_DONTDUMP`)。
    Left,
}

/// 同じ内容のページをまとめてよいか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Merging {
    /// 指定が無い。
    #[default]
    Never,
    /// まとめてよい (`MADV_MERGEABLE`)。
    Asked,
}

/// 量を数える約束をするか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reservation {
    /// する。
    #[default]
    Counted,
    /// しない (`MAP_NORESERVE`)。
    Uncounted,
}

/// fork で子へ範囲を写すか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Copying {
    /// 写す。
    #[default]
    Copied,
    /// 子には無い (`MADV_DONTFORK`、`VM_DONTCOPY`)。
    Skipped,
}

/// fork した子で内容を残すか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wiping {
    /// 親と同じ内容。
    #[default]
    Kept,
    /// 0 のページ (`MADV_WIPEONFORK`、`VM_WIPEONFORK`)。
    Wiped,
}

/// `madvise` の付ける指定一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marking {
    /// 読み方。
    Reading(Reading),
    /// 大きなページ。
    HugePages(HugePages),
    /// コアに書くか。
    Dumping(Dumping),
    /// まとめてよいか。
    Merging(Merging),
    /// 子へ写すか。
    Copying(Copying),
    /// 子で内容を残すか。
    Wiping(Wiping),
}

/// 範囲の記録。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    /// 自分だけの所が書けたことがあり、量を数えている (`VM_ACCOUNT`)。書けなくしても残る。
    pub accounted: bool,
    /// `MAP_NORESERVE` で置いたか。
    pub reservation: Reservation,
    /// 読み方の予告。
    pub reading: Reading,
    /// 大きなページの指定。
    pub huge: HugePages,
    /// コアに書くか。
    pub dumping: Dumping,
    /// まとめてよいか。
    pub merging: Merging,
    /// fork で子へ写すか。
    pub copying: Copying,
    /// fork した子で内容を残すか。
    pub wiping: Wiping,
}

impl Area {
    /// 書ける自分だけの所なら、量を数えたと記す。
    ///
    /// # 契約
    /// - 後: 自分だけの所で書けて、数えない指定が無ければ `accounted`。他は前のまま @test(sake-process areas::tests::written_private_areas_stay_accounted)
    #[must_use]
    pub(super) fn accounting(mut self) -> Area {
        let private = match self.kind {
            Kind::Private | Kind::Stack | Kind::Object(_) | Kind::Absent(_) => true,
            Kind::Unreserved | Kind::Shared(_) | Kind::Shown(_) | Kind::Kernel(_) => false,
        };
        if private && self.prot.allows(Access::Write) && self.marks.reservation == Reservation::Counted {
            self.marks.accounted = true;
        }
        self
    }

    /// `marking` を付けた範囲。まとめてよい指定は、自分だけの所にだけ付く。
    const fn marked(mut self, marking: Marking) -> Area {
        match marking {
            Marking::Reading(reading) => self.marks.reading = reading,
            Marking::HugePages(huge) => self.marks.huge = huge,
            Marking::Dumping(dumping) => self.marks.dumping = dumping,
            Marking::Copying(copying) => self.marks.copying = copying,
            Marking::Wiping(wiping) => self.marks.wiping = wiping,
            Marking::Merging(merging) => {
                let shared = matches!(self.kind, Kind::Shared(_) | Kind::Shown(_) | Kind::Kernel(_));
                if !shared {
                    self.marks.merging = merging;
                }
            }
        }
        self
    }
}

impl Areas {
    /// `range` の使われている所に `marking` を付ける。空いた所は飛ばす。
    ///
    /// # 契約
    /// - 後: `range` の使われている所の記録に `marking` が付き、他は変わらない @test(sake-process areas::tests::marking_changes_only_the_asked_range)
    pub fn mark(&mut self, range: &Range<u64>, marking: Marking) {
        self.rewrite(range, |part| Some(part.marked(marking)));
    }
}
