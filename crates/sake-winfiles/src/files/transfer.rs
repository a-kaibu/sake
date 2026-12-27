//! 長さと位置と、読み書きの始めと終わり。

use sake_host::{FoldedPath, Namespace};
use sake_num::{Absent, OrAbsent as _};

use crate::attributes::Marks;
use crate::stamps::Wishes;

use super::{FileKey, Files, Length, Written};
use super::open_file::{OpenFile, Unsent};

impl Files {
    /// 開いているファイルの今の長さ。
    ///
    /// # 契約
    /// - 拒む: ゲストが閉じたか無い鍵なら `None`
    /// - 後: そのファイルの道筋の今の長さ @test(open_files_follow_the_model)
    #[must_use]
    pub fn length(&self, key: FileKey) -> Option<u64> {
        self.get(key).and_then(|file| self.known_length(&file.path))
    }

    /// 表にある (ゲストが閉じて要求の終端を待つものも含む) 道筋 `path` の今の長さ。
    ///
    /// # 契約
    /// - 拒む: `path` を開いたものが表に無ければ `None`
    /// - 後: その道筋の今の長さ @test(open_files_follow_the_model)
    #[must_use]
    pub fn known_length(&self, path: &FoldedPath) -> Option<u64> {
        self.lengths.get(&self.linked.subject(path)).copied()
    }

    /// 次に読み書きする位置を変える。
    ///
    /// # 契約
    /// - 後: ゲストが閉じていなければ位置を `position` にする。他は何もしない @test(open_files_follow_the_model)
    #[flux_rs::spec(fn(&mut Self, FileKey, u64))]
    pub fn seek(&mut self, key: FileKey, position: u64) {
        if let Some(file) = self.open.get_mut(&key).filter(|file| file.held()) {
            file.position = position;
        }
    }

    /// ゲストがまだ閉じていないファイル。
    ///
    /// # 契約
    /// - 拒む: ゲストが閉じたか無い鍵なら `None`
    /// - 後: そのファイル @test(open_files_follow_the_model)
    #[must_use]
    pub fn get(&self, key: FileKey) -> Option<&OpenFile> {
        self.open.get(&key).filter(|file| file.held())
    }

    /// 未完了の要求を一つ数える。
    ///
    /// # 契約
    /// - 後: 表にあれば未完了の要求を一つ足す (閉じられていても数える) @test(open_files_follow_the_model)
    pub fn begin(&mut self, key: FileKey) {
        if let Some(file) = self.open.get_mut(&key) {
            file.in_flight = file.in_flight.saturating_add(1);
        }
    }

    /// 要求が終端した。`advance` だけ位置を進め (`wrote` が時刻なら、その時刻に書いたものとして長さを位置まで伸ばし)、
    /// 閉じられていて他に要求が無ければホストでも閉じる。
    ///
    /// # 契約
    /// - 後: 表にあれば未完了の要求を一つ減らし、位置を進め、1 バイト以上の書き込みなら書いた印を付けて道筋の長さを位置まで伸ばし、時刻を [`Stamps::wrote`] で動かす (動かさないと決めた時刻は残す)。閉じられて要求が無くなれば表から外してホストで閉じる @test(open_files_follow_the_model)
    /// - 順序: 長さを伸ばしてから、閉じるかを決める @test(open_files_follow_the_model)
    #[flux_rs::spec(fn<N>(&mut Self, FileKey, u64, Option<u64>, &mut N))]
    pub fn end<N: Namespace + ?Sized>(&mut self, key: FileKey, advance: u64, wrote: Option<u64>, storage: &mut N) {
        let start = self.open.get(&key).map(OpenFile::position).absent(Absent::NotFound, 0);
        self.end_at(key, sake_geom::Span { start, len: advance }, wrote, true, storage);
    }

    /// 位置 `start` から始めた要求が `done` バイトで終端した。`moves` ならファイルの位置をその終わりへ動かす。
    ///
    /// # 契約
    /// - 後: 表にあれば未完了の要求を一つ減らし、1 バイト以上なら `moves` のとき位置を転送した範囲の終わりにし、1 バイト以上の書き込みなら書いた印を付けて道筋の長さを範囲の終わりまで伸ばし、書いた時刻を `wrote` にする。閉じられて要求が無くなれば表から外してホストで閉じる @test(open_files_follow_the_model) @test(sake::guests asyncio::the_default_host_matches_windows)
    /// - 順序: 長さを伸ばしてから、閉じるかを決める @test(open_files_follow_the_model)
    #[flux_rs::spec(fn<N>(&mut Self, FileKey, sake_geom::Span<u64>, Option<u64>, bool, &mut N))]
    pub fn end_at<N: Namespace + ?Sized>(&mut self, key: FileKey, sake_geom::Span { start, len: done }: sake_geom::Span<u64>, wrote: Option<u64>, moves: bool, storage: &mut N) {
        let Some(file) = self.open.get_mut(&key) else { return };
        file.in_flight = file.in_flight.saturating_sub(1);
        let subject = self.linked.subject(&file.path);
        let end = start.saturating_add(done);
        if moves && done > 0 {
            file.position = end;
        }
        // 0 バイトの書き込みは、書いた時刻も長さも変えない (guest/chgkinds.golden の write.empty)。
        if let Some(now) = wrote.filter(|_| done > 0) {
            let grew = self.lengths.get_mut(&subject).is_some_and(|len| end > std::mem::replace(len, (*len).max(end)));
            file.unsent = file.unsent.after(grew);
            self.stamps.wrote(subject.path(), now, file.pinned);
        }
        self.sweep(key, storage);
    }

    /// ファイルの長さを変える要求 (SetEndOfFile) が時刻 `now` に済んだ。位置は変えない。
    ///
    /// # 契約
    /// - 拒む: 無い鍵なら `None`
    /// - 後: 表にあれば、その道筋の長さを `len` にし (位置はそのまま)、印に ARCHIVE を足し、時刻を [`Stamps::wrote`] で動かして、変わったものを返す。このハンドルで前に書いた分もこれで伝わり、閉じても伝えない (guest/chgkinds.golden の set_end・close.set_end) @test(sake::guests setend::the_default_host_matches_windows) @test(sake::guests fileattr::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(&mut Self, FileKey, Length) -> Option<Written>)]
    pub fn resize(&mut self, key: FileKey, Length { len, now }: Length) -> Option<Written> {
        let file = self.open.get_mut(&key)?;
        let mut sized = std::mem::replace(&mut file.unsent, Unsent::Nothing) == Unsent::Grown;
        let subject = self.linked.subject(&file.path);
        if let Some(known) = self.lengths.get_mut(&subject) {
            sized |= *known != len;
            *known = len;
        }
        // 長さを変えたファイルはすぐ ARCHIVE を持つ (guest/fileattr.golden の open.set_end)。
        let path = file.path.clone();
        let pinned = file.pinned;
        self.stamps.wrote(subject.path(), now, pinned);
        let archived = self.archive(&path);
        Some(Written { path, sized, archived })
    }

    /// 開いたファイルの三つの時刻を、時刻 `now` に `wishes` で決めた (SetFileTime)。
    ///
    /// # 契約
    /// - 後: 表にあれば、その道筋の時刻を [`Stamps::set`] で決め、このハンドルで動かさない時刻を [`Pinned::after`] にする @test(open_files_follow_the_model) @test(sake::guests timekeep::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, FileKey, Wishes, u64))]
    pub fn set_times(&mut self, key: FileKey, wishes: Wishes, now: u64) {
        let Some(file) = self.open.get_mut(&key) else { return };
        file.pinned = file.pinned.after(wishes);
        self.stamps.set(self.linked.subject(&file.path).path(), wishes, now);
    }

    /// 道筋 `path` のファイルの覚えている印に ARCHIVE を足す (覚えていないファイルは作った直後と同じく ARCHIVE を持つ)。
    ///
    /// # 契約
    /// - 後: `path` の印がファイルの印なら ARCHIVE を足す。ディレクトリの印と覚えていない名前は変えない。足して印が変わったかを返す @test(sake::guests fileattr::the_default_host_matches_windows)
    pub(super) fn archive(&mut self, path: &FoldedPath) -> bool {
        let Some(Marks::File(marks)) = self.marks.get_mut(&self.linked.subject(path)) else { return false };
        let before = std::mem::replace(marks, marks.archived());
        before != *marks
    }
}
