//! 書き込み。

use crate::{Answer, Case, Failure, Files, Manner, Reading, Refusal};
use crate::counter::COUNT_LEN;
use crate::pipe::Room;
use crate::shown::SocketKind;
use crate::store::Store;
use crate::table::{READABLE_NOW, Status, Target};

use super::{after, place, stored};

impl<S: Store> Files<S> {
    /// 今の位置 (追記なら終わり) へ書き、位置を進める。
    ///
    /// # 契約
    /// - 拒む: 書けない記述子なら `Refusal::BadDescriptor`、書けない種類か、置けなければ `Refusal`、確かめていない使い方なら `Failure::Unmeasured`
    /// - 後: `data` の全てを書いた @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.store, self.table, self.tree — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    #[flux_rs::spec(fn(&mut Self, i32, &[u8]) -> Result<(), Failure>)]
    pub fn write(&mut self, fd: i32, data: &[u8]) -> Answer<()> {
        self.write_part(fd, data, data.len())
    }

    /// `asked` バイトを書けと頼まれたうちの、始めの `data` だけを書く。
    ///
    /// # 契約
    /// - 拒む: [`Files::write`] と同じ。パイプに待たずに入り切らなければ `Refusal::WouldBlock`
    /// - 後: `data` の全てを書いた。パイプのページへの分かれ方は `asked` で決まる @test(pipes_match_linux)
    /// - 失敗: 変えうる self.store, self.table, self.tree — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    #[flux_rs::spec(fn(&mut Self, i32, &[u8], usize) -> Result<(), Failure>)]
    pub fn write_part(&mut self, fd: i32, data: &[u8], asked: usize) -> Answer<()> {
        let description = self.table.description(fd)?;
        if !description.opened.access.writes() {
            return Err(Refusal::BadDescriptor.into());
        }
        match description.target {
            Target::Node(id) => {
                let content = self.content(id)?;
                if data.is_empty() {
                    return Ok(());
                }
                let from = if description.opened.status.has(Status::APPEND) { self.end(id)? } else { description.offset };
                let to = after(from, data.len())?;
                self.within_size_limit(place(to)?)?;
                self.disown(id)?;
                let reached = self.reach_open(fd, id)?;
                self.store.write(content, place(from)?, data).map_err(stored)?;
                self.tree.modified(&reached)?;
                self.table.description_mut(fd)?.offset = to;
            }
            Target::PipeRead(id) | Target::PipeWrite(id) => {
                if self.rules.reading == Reading::Deferred {
                    self.table.stamp_pipe(id, true, self.tree.now())?;
                }
                self.table.give(id, data, asked, &self.rules)?;
            }
            Target::Fifo { node, pipe, .. } => {
                self.table.give(pipe, data, asked, &self.rules)?;
                if !data.is_empty() {
                    self.tree.stamp_written(node)?;
                }
            }
            Target::Terminal { .. } | Target::Ring(_) => return Err(Refusal::Invalid.into()),
            Target::Outside(_) => return Err(Failure::Unmeasured(Case::Outside)),
            Target::Socket(id) if self.table.mail().holds(id) => return self.send_message(fd, None, data),
            Target::Socket(id) if self.table.paired(fd).is_some() => {
                self.table.pairs_mut().send(id, data)?;
                // (何も送らなければ、相手は起きない)
                if !data.is_empty() {
                    self.table.stir_peer(id, READABLE_NOW);
                    self.table.alert_peer(id, crate::terminal::Waking::Input);
                }
            }
            Target::Socket(_) => return Err(self.outside(Refusal::NotConnected)),
            // (繋がっていない TCP への書き込みは、空でも EPIPE)
            // (入り切らない書き込みは、OS の層が `internet_send` で分けて書く)
            // (問い合わせを読むのは OS の層で、書き込みもそこで受ける)
            Target::Route(_) => return Err(Failure::Unmeasured(Case::InetOperation)),
            Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Process(_) | Target::Listener(_) => {
                let Ok(value) = <&[u8; COUNT_LEN]>::try_from(data) else { return Err(Refusal::Invalid.into()) };
                self.add_count(fd, u64::from_le_bytes(*value))?;
            }
            Target::Inet(id) if self.table.internet_kind(id)? == SocketKind::Datagram => self.datagram_send(fd, None, data)?,
            Target::Inet(_) => {
                if self.internet_send(fd, data)? < data.len() {
                    return Err(Failure::Unmeasured(Case::FullSocket));
                }
            }
        }
        if !data.is_empty() {
            self.table.description_mut(fd)?.opened.written = true;
        }
        Ok(())
    }

    /// パイプへ `len` バイトを書くときに、待たずに入る分。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、読む側が無ければ `Refusal::NoReader`
    /// - 後: 待たずに入る長さ。パイプの書く側でなければ `None` @test(pipes_match_linux)
    pub fn vacancy(&self, fd: i32, len: usize) -> Answer<Option<Room>> {
        let description = self.table.description(fd)?;
        match description.target {
            Target::PipeWrite(id) => self.table.vacancy(id, len, &self.rules).map(Some),
            Target::Fifo { pipe, .. } if description.opened.access.writes() => self.table.vacancy(pipe, len, &self.rules).map(Some),
            Target::PipeRead(_) | Target::Node(_) | Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Fifo { .. } | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => Ok(None),
        }
    }

    /// ファイルの `at` からの内容 `data` を、ページのままパイプへ並べる。
    ///
    /// # 契約
    /// - 拒む: パイプの書く側でなければ `Refusal::BadDescriptor`、読む側が無ければ `Refusal::NoReader`
    /// - 後: 入った長さ。一杯なら 0 @test(pipes_match_linux)
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, i32, &[u8], u64) -> Result<usize, Failure>)]
    pub fn lay(&mut self, fd: i32, data: &[u8], at: u64) -> Answer<usize> {
        let description = self.table.description(fd)?;
        match description.target {
            Target::PipeWrite(id) => self.table.lay(id, data, at, &self.rules),
            Target::Fifo { pipe, .. } if description.opened.access.writes() => self.table.lay(pipe, data, at, &self.rules),
            Target::PipeRead(_) | Target::Node(_) | Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Fifo { .. } | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => Err(Refusal::BadDescriptor.into()),
        }
    }

    /// 位置を決めて書く。今の位置は変わらない。
    ///
    /// # 契約
    /// - 拒む: 書けない記述子なら `Refusal::BadDescriptor`、位置の無いものなら `Refusal::NotSeekable`、負の位置なら `Refusal::Invalid`
    /// - 後: `data` の全てを書いた @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.store, self.table, self.tree — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    /// - 順序: -1 の位置 (Linux は全ての負の位置) を、記述子より先に断る @test(every_case_answers_as_macos_did)
    #[flux_rs::spec(fn(&mut Self, i32, &[u8], i64) -> Result<(), Failure>)]
    pub fn write_at(&mut self, fd: i32, data: &[u8], offset: i64) -> Answer<()> {
        if offset == -1 {
            return Err(Refusal::Invalid.into());
        }
        self.located(fd, offset)?;
        let id = self.writable(fd)?;
        let content = self.content(id)?;
        // (Linux は、追記のファイルなら、頼まれた位置によらず終わりへ書く)
        let offset = if self.rules.manner == Manner::Linux && self.table.description(fd)?.opened.status.has(Status::APPEND) { self.end(id)? } else { offset };
        let at = place(offset)?;
        let end = after(offset, data.len())?;
        if !data.is_empty() {
            self.within_size_limit(place(end)?)?;
            self.disown(id)?;
            let reached = self.reach_open(fd, id)?;
            self.store.write(content, at, data).map_err(stored)?;
            self.tree.modified(&reached)?;
        }
        self.table.description_mut(fd)?.opened.written = true;
        Ok(())
    }
}
