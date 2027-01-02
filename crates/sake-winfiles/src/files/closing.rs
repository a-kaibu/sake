//! 複製と閉じる。

use sake_host::{Change, FoldedPath, Namespace};

use super::{Closing, FileKey, Files, Length, Written};
use super::open_file::{OpenFile, Unsent};

impl Files {
    /// 開いたファイルのハンドルを一つ写した (DuplicateHandle)。位置も共有の条件も同じものを共にする。
    ///
    /// # 契約
    /// - 後: ゲストが閉じていなければハンドルの数を一つ増やす。他は何もしない @test(open_files_follow_the_model)
    pub fn duplicated(&mut self, key: FileKey) {
        if let Some(file) = self.open.get_mut(&key).filter(|file| file.held()) {
            file.handles = file.handles.saturating_add(1);
        }
    }

    /// `key` の全てのハンドルを手放す: 数を 0 にし、掛けた錠を外す。数を 0 にするのはここだけなので、錠が閉じたハンドルに残らない。
    ///
    /// # 契約
    /// - 拒む: 無い鍵なら `None`
    /// - 後: ハンドルの数を 0 にし、掛けた錠を外し、そのファイルを返す @test(open_files_follow_the_model)
    pub(super) fn release(&mut self, key: FileKey) -> Option<&OpenFile> {
        self.locks.retain(|lock| lock.owner != key);
        let file = self.open.get_mut(&key)?;
        file.handles = 0;
        Some(file)
    }

    /// `key` のハンドルを一つ閉じるとファイルが消えるのに、終端していない要求が残っているか。
    ///
    /// # 契約
    /// - 後: 同じ道筋の最後のハンドルで、消えると決まっているか決まり、同じ道筋のどれかに終端していない要求があれば真 @test(open_files_follow_the_model)
    #[must_use]
    pub fn vanishes_busy(&self, key: FileKey) -> bool {
        self.get(key).is_some_and(|file| {
            let shared = file.handles > 1 || self.open.iter().any(|(other, holder)| *other != key && holder.held() && holder.path == file.path);
            !shared && (file.opening.vanishes || self.vanishing.contains(&file.path)) && self.open.values().any(|other| other.busy() && other.path == file.path)
        })
    }

    /// ゲストがファイルのハンドルを一つ閉じた。未完了の要求が終わるまで、ホストのファイルは開いたままにする。
    ///
    /// 消えると決まったファイルは、同じ道筋の最後のハンドルが閉じたときに記憶域から消す。記憶域が断れば名前は残り、Windows と同じく
    /// 閉じた側には伝わらない。
    ///
    /// # 契約
    /// - 前: [`Files::vanishes_busy`] でない @caller
    /// - 拒む: 無い鍵か、最後のハンドルでないなら空 (伝える変化が無い)
    /// - 後: ハンドルの数を一つ減らし、残っていれば他は変えない。最後のハンドルなら、掛けた錠を外し、書いていれば道筋の印に ARCHIVE を足して変わったものを返し、未完了の要求が無ければ表から外してホストで閉じる。同じ道筋が他に無ければその長さを忘れる。消えるファイルとして開いていれば消えると決まり、道筋を開いたハンドルが他に無ければ記憶域から消して、消えた道筋を返す @test(open_files_follow_the_model) @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests closedel::the_default_host_matches_windows)
    /// - 順序: ホストで閉じてから記憶域から消す @test(open_files_follow_the_model)
    pub fn close<N: Namespace + ?Sized>(&mut self, key: FileKey, storage: &mut N) -> Closing {
        let Some(file) = self.open.get_mut(&key) else { return Closing::default() };
        if file.handles > 1 {
            file.handles = file.handles.saturating_sub(1);
            return Closing::default();
        }
        let (path, vanishes, held) = (file.path.clone(), file.opening.vanishes, file.held());
        let mut written = self.release(key).and_then(|file| (file.unsent != Unsent::Nothing).then(|| Written { path: file.path.clone(), sized: file.unsent == Unsent::Grown, archived: false }));
        // 書いたファイルは閉じたときに ARCHIVE を持つ (guest/fileattr.golden の open.write、書いた直後はまだ持たない)。
        if let Some(written) = &mut written {
            written.archived = self.archive(&written.path);
        }
        if let Some(len) = self.known_length(&path) {
            self.refresh(&path, len);
        }
        self.sweep(key, storage);
        if held && vanishes {
            self.vanishing.insert(path.clone());
        }
        let gone = !self.held_at(&path) && self.vanishing.remove(&path);
        let removed = (gone && storage.change(&path.clone().into_path(), Change::RemoveFile).is_ok()).then_some(path);
        Closing { written, removed }
    }

    /// 読むためだけに互換層が開いたファイル (初期化ファイル、ファイルのフォントとカーソル) を、全部読む要求が終わった後に閉じる。
    ///
    /// # 契約
    /// - 前: このファイルには書いておらず (伝える変化が無い)、消えるファイルでも消えるのを待つファイルでもない @caller
    /// - 後: 進んだ位置 `read` で要求を一つ終え、表から外してホストで閉じる @test(sake::guests profile::the_default_host_matches_windows)
    #[flux_rs::spec(fn<N>(&mut Self, FileKey, u64, &mut N))]
    pub fn finish_reading<N: Namespace + ?Sized>(&mut self, key: FileKey, read: u64, storage: &mut N) {
        self.end(key, read, None, storage);
        self.release(key);
        self.sweep(key, storage);
    }

    /// ファイルの先頭から `wrote` バイトを時刻 `now` に書き終えた。長さと時刻を伸ばし、閉じる (WritePrivateProfileStringA)。
    ///
    /// # 契約
    /// - 後: [`Files::end_at`] で書いた分を伝え、このファイルを閉じる @test(sake::guests profwrite::the_default_host_matches_windows)
    pub fn finish_writing<N: Namespace + ?Sized>(&mut self, key: FileKey, Length { len: wrote, now }: Length, storage: &mut N) {
        self.end_at(key, sake_geom::Span { start: 0, len: wrote }, Some(now), false, storage);
        self.release(key);
        self.sweep(key, storage);
    }

    /// プロセスが終わった: 全てのファイルを、未完了の要求があっても閉じ、消えるファイルを記憶域から消す。
    ///
    /// # 契約
    /// - 後: [`Files::close_all`] の通りに閉じ、消えると決まったか、消えるファイルとしてハンドルの残るものを記憶域から消し、消えた道筋を順に返す @test(open_files_follow_the_model) @test(sake::guests closeexit::the_default_host_matches_windows)
    /// - 順序: 全て閉じてから道筋の順に消す @test(open_files_follow_the_model)
    pub fn exit<N: Namespace + ?Sized>(&mut self, storage: &mut N) -> Vec<FoldedPath> {
        let mut gone = std::mem::take(&mut self.vanishing);
        for file in self.open.values() {
            if file.held() && file.opening.vanishes {
                gone.insert(file.path.clone());
            }
        }
        self.close_all(storage);
        let mut removed = Vec::new();
        for path in gone {
            if storage.change(&path.clone().into_path(), Change::RemoveFile).is_ok() {
                removed.push(path);
            }
        }
        removed
    }

    /// 実行をやめる: 全てのファイルを、未完了の要求があっても閉じる。プロセスは終わっていない (保存から続けられる) ので、消えるファイルも
    /// 記憶域に残す。
    ///
    /// # 契約
    /// - 後: 鍵の順に全てのファイルをホストで閉じ、表と錠と長さを空にする (未完了の要求があっても)。次の鍵と名前の属性は残す @test(open_files_follow_the_model) @test(closing_everything_drops_the_locks)
    /// - 順序: 鍵の順に閉じる @test(open_files_follow_the_model)
    pub fn close_all<N: Namespace + ?Sized>(&mut self, storage: &mut N) {
        // 欄を全て挙げる: 欄を足したら、閉じたときに残すかをここで決めないとコンパイルできない。
        let Self { open, next: _, lengths, marks: _, locks, stamps: _, vanishing, linked: _, listed: _, directories, securities: _, pins: _, images: _ } = self;
        directories.clear();
        locks.clear();
        lengths.clear();
        vanishing.clear();
        for file in std::mem::take(open).into_values() {
            storage.close(file.token);
        }
    }

    /// 表に残っている数 (閉じられたが未完了の要求を持つものを含む)。
    ///
    /// # 契約
    /// - 後: 表に残っている数 (閉じられたが未完了の要求を持つものを含む) @test(open_files_follow_the_model)
    #[must_use]
    pub fn len(&self) -> usize {
        self.open.len()
    }

    /// 表が空か。
    ///
    /// # 契約
    /// - 後: 表が空か @test(open_files_follow_the_model)
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    /// 閉じられて未完了の要求が無ければ表から外してホストで閉じ、同じ道筋が他に無ければ長さを忘れる。他は何もしない。
    pub(super) fn sweep<N: Namespace + ?Sized>(&mut self, key: FileKey, storage: &mut N) {
        if self.open.get(&key).is_some_and(|file| !file.held() && file.in_flight == 0)
            && let Some(file) = self.open.remove(&key)
        {
            storage.close(file.token);
            let subject = self.linked.head(&file.path);
            if !self.open.values().any(|other| self.linked.head(&other.path) == subject) {
                self.lengths.remove(subject);
            }
        }
    }
}
