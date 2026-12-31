//! URL キャッシュ。機械に一つで、全てのプロセスが同じものを使う。
//!
//! 全て Windows 実機で測った (docs/measured/wininet.md の「キャッシュ」)。
//! - 入れるのは GET への状態 200 の返事で、本文を終わりまで読んだものだけ。
//! - 使うたびに、返すか、条件を付けて問い直すか、そのまま取り直すかを [`Cache::look`] が決める。

mod fresh;
mod stored;
#[cfg(test)]
mod tests;

use kome::ProcessId;
use sake_ordered::BTreeMap;
use sake_save::Save;

pub use fresh::{Life, stamp};
pub use stored::{passing, storable, uncacheable};

use super::Header;
use super::head::Head;

/// 覚えた返事。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Stored {
    /// 状態の行と、覚えるヘッダー (`Expires` と `Last-Modified` は持たない)。
    head: Head,
    /// `Last-Modified` の値。
    modified: Option<Vec<u8>>,
    /// 新しさの決め方。
    life: Life,
    /// 返事か 304 を受けた時刻 (FILETIME)。
    checked: u64,
    /// 期限の無い返事を受けたプロセス。
    holder: Option<ProcessId>,
    /// 本文。
    body: Vec<u8>,
}

/// どう使いたいか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    /// 旗なし。
    Usual,
    /// INTERNET_FLAG_FROM_CACHE。
    Only,
    /// INTERNET_FLAG_RESYNCHRONIZE。
    Resynchronize,
    /// INTERNET_FLAG_HYPERLINK。
    Hyperlink,
}

/// 引いた答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lookup {
    /// 覚えた返事を返す。
    Serve(Head, Vec<u8>),
    /// 条件を付けて問い直す。
    Revalidate(Vec<Header>),
    /// そのまま取る。
    Fetch,
    /// `Only` で、覚えが無い。
    Miss,
}

/// 引く人と時刻。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asker {
    /// 呼んだプロセス。
    pub process: ProcessId,
    /// 今 (FILETIME)。
    pub now: u64,
}

/// URL ごとの覚え。
#[derive(Debug, Default, Save)]
pub struct Cache {
    entries: BTreeMap<Vec<u8>, Stored>,
}

impl Cache {
    /// `url` を `policy` で引く。
    ///
    /// # 契約
    /// - 後: 覚えが無ければ `Only` は `Miss`、他は `Fetch`。`Only` は古くても返す。古い返事は `ETag` か `Last-Modified` があれば問い直し、無ければ取り直す
    ///   @test(an_entry_is_served_only_while_fresh) @test(only_never_asks_the_server)
    #[must_use]
    pub fn look(&self, url: &[u8], policy: Policy, asker: Asker) -> Lookup {
        let Some(entry) = self.entries.get(url) else {
            return if policy == Policy::Only { Lookup::Miss } else { Lookup::Fetch };
        };
        let serve = match policy {
            Policy::Only => true,
            Policy::Resynchronize => false,
            Policy::Usual => entry.fresh(asker),
            Policy::Hyperlink => entry.fresh(asker) && entry.life != Life::Session,
        };
        if serve {
            return Lookup::Serve(entry.shown(), entry.body.clone());
        }
        let conditions = entry.conditions();
        if conditions.is_empty() { Lookup::Fetch } else { Lookup::Revalidate(conditions) }
    }

    /// `url` の GET に状態 `status` の返事が来た。200 と 404 と 410 は古い覚えを捨てる。
    ///
    /// # 契約
    /// - 後: 他の状態では覚えは変わらない @test(only_some_statuses_drop_the_entry)
    pub fn answered(&mut self, url: &[u8], status: u16) {
        if matches!(status, 200 | 404 | 410) {
            self.entries.remove(url);
        }
    }

    /// `url` の覚えを捨てる (本文を送る GET でない要求)。
    pub fn forget(&mut self, url: &[u8]) {
        self.entries.remove(url);
    }

    /// 本文を読み切った返事を覚える。
    ///
    /// # 契約
    /// - 後: 次に引くと同じ本文 @test(an_entry_is_served_only_while_fresh)
    pub fn keep(&mut self, url: Vec<u8>, mut entry: Stored, body: Vec<u8>) {
        entry.body = body;
        self.entries.insert(url, entry);
    }

    /// `url` の覚えに 304 の返事 `head` を重ねて、返す返事を作る。覚えが消えていれば `None`。
    ///
    /// # 契約
    /// - 後: 本文は変わらず、返すヘッダーは 304 のヘッダーで置き換わる @test(a_not_modified_answer_keeps_the_body)
    #[must_use]
    pub fn renew(&mut self, url: &[u8], head: &Head, asker: Asker) -> Option<(Head, Vec<u8>)> {
        let mut entry = self.entries.remove(url)?;
        entry.renew(head, asker);
        let answer = (entry.shown(), entry.body.clone());
        self.entries.insert(url.to_vec(), entry);
        Some(answer)
    }

    /// プロセス `process` が終わった。期限の無い覚えは次に問い直す。
    ///
    /// # 契約
    /// - 後: そのプロセスの受けた期限の無い返事は、番号を使い回した次のプロセスにも古い @test(a_session_entry_goes_stale_with_its_process)
    pub fn ended(&mut self, process: ProcessId) {
        for entry in self.entries.values_mut() {
            if entry.holder == Some(process) {
                entry.holder = None;
            }
        }
    }
}
