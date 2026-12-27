//! 範囲の鍵。

use sake_host::FoldedPath;

use super::{FileKey, Files, Hold, Lock, Span, Usage};

impl Files {
    /// 道筋 `path` のファイルの範囲 `span` に掛かっている錠のうち、`refuses` が真になるものがあるか (`refuses` は、`key` のハンドルのものかと掛け方を受け取る)。
    ///
    /// # 契約
    /// - 後: ゲストが閉じていない同じ道筋の、`span` とぶつかる錠のどれかで `refuses` が真か @test(open_files_follow_the_model)
    pub(super) fn any_lock(&self, path: &FoldedPath, key: Option<FileKey>, span: Span, refuses: impl Fn(bool, Hold) -> bool) -> bool {
        let subject = self.linked.subject(path);
        self.locks.iter().any(|lock| lock.span.collides(span) && refuses(Some(lock.owner) == key, lock.hold) && self.get(lock.owner).is_some_and(|file| self.linked.subject(&file.path) == subject))
    }

    /// `key` のハンドルで範囲 `span` を `usage` のように使うのを、同じファイルの錠が拒むか。
    ///
    /// # 契約
    /// - 後: ぶつかる錠のどれかが使い方を拒むか ([`Hold::refuses_use`])。閉じたか無い鍵なら偽 @test(open_files_follow_the_model)
    #[must_use]
    pub fn barred(&self, key: FileKey, span: Span, usage: Usage) -> bool {
        self.get(key).is_some_and(|asker| self.any_lock(&asker.path, Some(key), span, |own, hold| hold.refuses_use(own, usage)))
    }

    /// 道筋 `path` のファイルの範囲 `span` を、新しく開いて `usage` のように使うのを錠が拒むか。
    ///
    /// # 契約
    /// - 後: ぶつかる錠のどれかが、他のハンドルの使い方として拒むか ([`Hold::refuses_use`]) @test(open_files_follow_the_model)
    #[must_use]
    pub fn locked(&self, path: &FoldedPath, span: Span, usage: Usage) -> bool {
        self.any_lock(path, None, span, |own, hold| hold.refuses_use(own, usage))
    }

    /// `key` のハンドルで範囲 `span` に錠を掛ける (錠は `key` を閉じるまで残る)。
    ///
    /// # 契約
    /// - 後: 同じファイルのどの錠も拒まなければ ([`Hold::refuses_lock`]) 掛けて真、拒むか閉じた鍵なら何もせずに偽 @test(open_files_follow_the_model)
    pub fn lock(&mut self, key: FileKey, span: Span, hold: Hold) -> bool {
        let free = self.lockable(key, span, hold);
        if free {
            self.locks.push(Lock { owner: key, span, hold });
        }
        free
    }

    /// `key` のハンドルで範囲 `span` に `hold` の錠を今掛けられるか。
    ///
    /// # 契約
    /// - 後: 同じファイルのどの錠も拒まないか ([`Hold::refuses_lock`])。閉じた鍵なら偽 @test(open_files_follow_the_model)
    pub(super) fn lockable(&self, key: FileKey, span: Span, hold: Hold) -> bool {
        self.get(key).is_some_and(|file| !self.any_lock(&file.path, Some(key), span, |own, held| held.refuses_lock(own, hold)))
    }

    /// `key` のハンドルで掛けた、ちょうど範囲 `span` の錠を一つ外す (排他と共有の両方があれば排他を先に外す)。
    ///
    /// # 契約
    /// - 後: 同じ範囲の錠があれば、排他のもの、無ければ共有のものを一つ外して真。無いか閉じた鍵なら偽 @test(open_files_follow_the_model)
    pub fn unlock(&mut self, key: FileKey, span: Span) -> bool {
        let found = [Hold::Exclusive, Hold::Shared].into_iter().find_map(|hold| self.locks.iter().position(|lock| *lock == Lock { owner: key, span, hold }));
        let Some(at) = found else { return false };
        self.locks.remove(at);
        true
    }
}
