//! 線の旗 (D2D1_PATH_SEGMENT): 縁を引かない線と、前の線との角を丸める線 (guest/d2ddash.golden の flag.* の行)。

use super::figure::{Contour, Piece, same};
use super::pen::Cap;

#[cfg(kani)]
mod proofs;

/// 一本の線の旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Flags {
    /// 縁を引かないか (D2D1_PATH_SEGMENT_FORCE_UNSTROKED)。
    pub(super) hidden: bool,
    /// 前の線との角を丸めるか (D2D1_PATH_SEGMENT_FORCE_ROUND_LINE_JOIN)。
    pub(super) round: bool,
}

impl Flags {
    /// 旗の無い線。
    pub(super) const PLAIN: Flags = Flags { hidden: false, round: false };

    /// 旗の語 `flags` の線。
    ///
    /// # 契約
    /// - 後: 1 の桁が縁を引かない旗、2 の桁が角を丸める旗 @kani(d2d_marks_read_flags)
    ///
    /// 篩型で絞らない: 語はどの値でも (桁を見るだけ)
    #[flux_rs::spec(fn(u32) -> Flags)]
    pub(super) const fn of(flags: u32) -> Flags {
        Flags { hidden: flags & 1 != 0, round: flags & 2 != 0 }
    }
}

/// 続けて引く線の端。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rim {
    /// 輪郭の端。閉じた輪郭では、つながった始めの点。
    Whole,
    /// 縁を引かない線との境。
    Gap,
    /// 切れ目のある閉じた輪郭の、始めの点。前後の線をどちらも引く。
    Seam,
}

impl Rim {
    /// 端の形。輪郭の端なら `whole`、引かない線との境なら点線の端の形 `dash`、始めの点なら平ら。
    ///
    /// # 契約
    /// - 後: 端ごとの形 @test(sake::guests d2ddash::the_default_host_matches_windows)
    pub(super) const fn cap(self, whole: Cap, dash: Cap) -> Cap {
        match self {
            Rim::Whole => whole,
            Rim::Gap => dash,
            Rim::Seam => Cap::Flat,
        }
    }
}

/// 縁を引かない線で切った、続けて引く一続きの線。
#[derive(Clone, Debug)]
pub(super) struct Run {
    /// 線の輪郭。
    pub(super) contour: Contour,
    /// 始めと終わりの端。
    pub(super) rims: [Rim; 2],
}

impl Run {
    /// 長さの無い線の並びの、始めと終わりの端の形。`whole` は輪郭の両端、`dash` は点線の端。
    ///
    /// # 契約
    /// - 後: 閉じた輪郭は丸い。引かない線の次から始まる並びの始めは平らで、終わりの側だけを描く @test(sake::guests d2dmark::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 端はどれでも (選ぶだけ)
    #[flux_rs::spec(fn(&Self, [Cap; 2], Cap) -> [Cap; 2])]
    pub(super) const fn still(&self, [begin, finish]: [Cap; 2], dash: Cap) -> [Cap; 2] {
        let [start, end] = self.rims;
        if self.contour.closed { [Cap::Round; 2] } else { [start.cap(begin, Cap::Flat), end.cap(finish, dash)] }
    }
}

/// 続けて引く線の番号の範囲 (始めと、終わりの次)。
type Stretched = [usize; 2];

/// 線の旗の並び `marks` の `from` 番目からの、初めの続けて引く線の範囲。
///
/// # 契約
/// - 拒む: 引く線が残っていなければ `None`
/// - 後: 範囲の中は引く線だけで、範囲の前と次は引かない線か並びの端 @kani(d2d_marks_split_runs)
#[flux_rs::spec(fn(&[Flags], usize) -> Option<[usize; 2]>)]
fn stretch(marks: &[Flags], from: usize) -> Option<Stretched> {
    let mut start = None;
    for (index, mark) in marks.iter().enumerate().skip(from) {
        match start {
            None if !mark.hidden => start = Some(index),
            Some(first) if mark.hidden => return Some([first, index]),
            _ => {}
        }
    }
    start.map(|first| [first, marks.len()])
}

impl Contour {
    /// `index` 番目の線の旗。閉じる線は最後の線の次。
    ///
    /// # 契約
    /// - 後: 旗を置いていなければ [`Flags::PLAIN`] @test(sake::guests d2ddash::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (無い番号は旗が無い)
    #[flux_rs::spec(fn(&Self, usize) -> Flags)]
    pub(super) fn mark(&self, index: usize) -> Flags {
        self.marks.get(index).copied().unwrap_or(Flags::PLAIN)
    }

    /// 縁を引かない線で切った、続けて引く線の並び。
    ///
    /// # 契約
    /// - 後: 引かない線が無ければ元の輪郭が一つ。あれば、続けて引く線ごとの開いた輪郭を、輪郭の始めから順に @test(sake::guests d2ddash::the_default_host_matches_windows)
    pub(super) fn runs(&self) -> Vec<Run> {
        let mut pieces = self.pieces.clone();
        let end = pieces.last().map_or(self.start, Piece::last);
        if self.closed && !same(end, self.start) {
            pieces.push(Piece::Line(self.start));
        }
        let marks: Vec<Flags> = (0..pieces.len()).map(|index| self.mark(index)).collect();
        if !marks.iter().any(|mark| mark.hidden) {
            return vec![Run { contour: self.clone(), rims: [Rim::Whole; 2] }];
        }
        let across = marks.first().zip(marks.last()).is_some_and(|(first, last)| !first.hidden && !last.hidden);
        let edge = match (self.closed, across) {
            (false, _) => Rim::Whole,
            (true, true) => Rim::Seam,
            (true, false) => Rim::Gap,
        };
        let mut runs = Vec::new();
        let mut next = stretch(&marks, 0);
        while let Some([from, to]) = next {
            let start = from.checked_sub(1).and_then(|index| pieces.get(index)).map_or(self.start, Piece::last);
            let contour = Contour {
                start,
                pieces: pieces.get(from..to).unwrap_or_default().to_vec(),
                marks: marks.get(from..to).unwrap_or_default().to_vec(),
                closed: false,
                filled: self.filled,
            };
            runs.push(Run { contour, rims: [if from == 0 { edge } else { Rim::Gap }, if to == pieces.len() { edge } else { Rim::Gap }] });
            next = stretch(&marks, to);
        }
        runs
    }

    /// [`Contour::runs`] の並びの、閉じた輪郭の始めの点をまたぐ二つを一つにつないだ並び。
    ///
    /// # 契約
    /// - 後: 始めの点の前後の線がどちらも引く線なら、最後の線の並びに始めの線の並びが続く @test(sake::guests d2ddash::the_default_host_matches_windows)
    pub(super) fn joined(&self) -> Vec<Run> {
        let mut runs = self.runs();
        if runs.first().is_some_and(|run| run.rims.starts_with(&[Rim::Seam])) {
            let first = runs.remove(0);
            if let Some(last) = runs.last_mut() {
                last.contour.pieces.extend(first.contour.pieces);
                last.contour.marks.extend(first.contour.marks);
                last.rims = [Rim::Gap; 2];
            }
        }
        runs
    }
}
