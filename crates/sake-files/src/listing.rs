//! 開いたディレクトリの列挙。

use crate::tree::mounts::Spot;
use sake_num::{Absent, OrAbsent as _};
use crate::directory::{END, FIRST, hash};
use crate::shown::Kind;
use crate::store::Store;
use crate::table::Target;
use crate::tree::NodeId;
use crate::{Answer, Case, Failure, Files, Manner, Refusal};

/// 列挙した名前一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// 名前。
    pub name: Box<[u8]>,
    /// 指すものの番号 (inode)。
    pub number: u64,
    /// 指すものの種類。
    pub kind: Kind,
    /// この名前の位置。前の名前の「次の位置」でもある。
    pub place: i64,
}

/// getdirentries64 の一件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dirent {
    /// この一件の長さ (d_reclen)。
    pub length: usize,
    /// 指すものの番号 (inode)。
    pub number: u64,
    /// 指すものの種類。
    pub kind: Kind,
    /// 書かれた綴りの名前。
    pub name: Box<[u8]>,
}

impl Dirent {
    fn new(name: &[u8], number: u64, kind: Kind) -> Dirent {
        // (名前の前に 21 バイトあり、後に 4 バイト以上空けて、次の一件を 8 の倍数に置く)
        Dirent { length: name.len().saturating_add(25).next_multiple_of(8), number, kind, name: name.into() }
    }
}

/// getdirentries64 の一回の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dirents {
    /// 読み始めた位置。
    pub position: i64,
    /// 返した名前。
    pub entries: Vec<Dirent>,
    /// 長いバッファなら、残りが無いか。
    pub end: Option<bool>,
}

/// この長さ以上のバッファは、終わりの 4 バイトに旗を置く (xnu の GETDIRENTRIES64_EXTENDED_BUFSIZE)。
const EXTENDED: usize = 1024;
/// これらのビットのある位置は、ディレクトリが返したものではない。
const FAR: i64 = 1 << 62;
/// `.` と `..` が初めの二つ。
const DOTS: i64 = 2;

impl<S: Store> Files<S> {
    /// macOS の getdirentries64: 今の位置から、`size` バイトに入るだけの名前。名前はハッシュの順。
    ///
    /// # 契約
    /// - 後: `.` と `..` に続けて名前のハッシュの順。続きの位置は、止まった名前の次から読む @test(every_listing_is_as_on_macos)
    pub fn read_directory(&mut self, fd: i32, size: usize) -> Answer<Dirents> {
        match self.rules.manner {
            Manner::Xnu => {}
            Manner::Linux => return Err(Failure::Unmeasured(Case::Listing)),
        }
        let description = self.table.description(fd)?;
        let position = description.offset;
        let id = match description.target {
            Target::Node(id) => id,
            Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Inet(_) | Target::Route(_) => return Err(Refusal::NotSupported.into()),
            Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => return Err(Refusal::NotDirectory.into()),
            Target::Outside(_) => return Err(Failure::Unmeasured(Case::Outside)),
        };
        if self.tree.kind(id)? != Kind::Directory || size == 0 {
            return Err(Refusal::Invalid.into());
        }
        if position & FAR != 0 {
            return Err(Refusal::WouldBlock.into());
        }
        let mut left = if size < EXTENDED { size } else { size.saturating_sub(4) };
        let mut entries = Vec::new();
        if position == 0 && !self.tree.is_nameless(id)? {
            entries.push(Dirent::new(b".", id.get(), Kind::Directory));
            entries.push(Dirent::new(b"..", self.tree.parent(self.tree.mounts.opened_at(self.table.description_id(fd)?, id))?.node.get(), Kind::Directory));
            left = left.checked_sub(entries.iter().map(|entry| entry.length).sum()).ok_or(Refusal::Invalid)?;
        }
        let mut count = (position & i64::from(u32::MAX)).max(DOTS);
        let directory = self.tree.directory(id)?;
        let all = directory.hashed();
        // 止まった名前の次からか、その前の名前の数から
        let start = match directory.stopped_after(position) {
            Some(after) => all.partition_point(|(order, _)| *order <= (hash(after), after)),
            None => match usize::try_from(count.saturating_sub(DOTS)) {
                Ok(skipped) => skipped.min(all.len()),
                // 負の数と usize に入らない数は、飛ばす名前が全て。
                Err(std::num::TryFromIntError { .. }) => all.len(),
            },
        };
        let mut last = directory.stopped_after(position).cloned();
        let mut end = true;
        for ((_, name), node) in all.get(start..).into_iter().flatten() {
            let entry = Dirent::new(name.spelled(), node.get(), self.tree.kind(*node)?);
            let Some(rest) = left.checked_sub(entry.length) else {
                end = false;
                break;
            };
            left = rest;
            count = count.saturating_add(1);
            last = Some((*name).clone());
            entries.push(entry);
        }
        let to = if end { END } else { self.tree.directory_mut(id)?.stop(count, last) };
        self.table.description_mut(fd)?.offset = to;
        if !entries.is_empty() {
            self.tree.accessed(id, self.rules.reading)?;
        }
        self.read_through(fd)?;
        Ok(Dirents { position, entries, end: (size >= EXTENDED).then_some(end) })
    }

    /// 列挙する、開いたディレクトリ。
    fn listing(&self, fd: i32) -> Answer<(Spot, i64)> {
        match self.rules.manner {
            Manner::Xnu => return Err(Failure::Unmeasured(Case::Listing)),
            Manner::Linux => {}
        }
        let description = self.table.description(fd)?;
        let id = match description.target {
            Target::Node(id) => id,
            Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => return Err(Refusal::NotDirectory.into()),
        };
        self.tree.directory(id)?;
        if !self.tree.numbered(id)? {
            self.tree.listable(id)?;
        }
        if self.tree.is_nameless(id)? { Err(Refusal::NoEntry.into()) } else { Ok((self.tree.mounts.opened_at(self.table.description_id(fd)?, id), description.offset)) }
    }

    /// 開いたディレクトリの、今の位置の名前。位置をその名前に合わせるが、次へは進めない ([`Files::pass`])。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、ディレクトリでなければ `Refusal::NotDirectory`、消されていれば `Refusal::NoEntry`、macOS なら `Failure::Unmeasured`
    /// - 後: `.`、`..`、付けたのが新しい順の名前。残りが無ければ `None` で、位置は終わり @test(listing_matches_linux)
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<Option<Listed>, Failure>)]
    pub fn listed(&mut self, fd: i32) -> Answer<Option<Listed>> {
        self.settle_descriptors()?;
        let (spot, at) = self.listing(fd)?;
        let id = spot.node;
        let (place, name, node) = match at {
            0 => (0, &b"."[..], id),
            1 => (1, &b".."[..], self.tree.parent(spot)?.node),
            END => return Ok(None),
            _ => {
                if self.tree.numbered(id)? {
                    let Some(found) = self.tree.process_from(id, at)? else {
                        self.table.description_mut(fd)?.offset = END;
                        return Ok(None);
                    };
                    return self.list_at(fd, found.place, found.name.into(), found.node);
                }
                let Some((place, name, node)) = self.tree.directory(id)?.from(at) else {
                    self.table.description_mut(fd)?.offset = END;
                    return Ok(None);
                };
                (place, name.bytes(), node)
            }
        };
        let name: Box<[u8]> = name.into();
        self.list_at(fd, place, name, node)
    }

    /// 位置 `place` の名前を、今の名前にする。
    fn list_at(&mut self, fd: i32, place: i64, name: Box<[u8]>, node: NodeId) -> Answer<Option<Listed>> {
        let listed = Listed { name, number: node.get(), kind: self.tree.kind(node)?, place };
        self.table.description_mut(fd)?.offset = place;
        Ok(Some(listed))
    }

    /// 開いたディレクトリの、今の名前の次の位置。
    ///
    /// # 契約
    /// - 前: 直前の [`Files::listed`] が名前を返した @caller
    /// - 拒む: [`Files::listed`] と同じ
    /// - 後: 次の名前の位置。残りが無ければ終わりの位置 @test(listing_matches_linux)
    pub fn after(&self, fd: i32) -> Answer<i64> {
        let (spot, at) = self.listing(fd)?;
        let id = spot.node;
        if self.tree.numbered(id)? && at != 0 {
            let next = if at == 1 { FIRST } else { at.saturating_add(1) };
            return Ok(match self.tree.process_from(id, next)? {
                Some(found) => found.place,
                None => END,
            });
        }
        Ok(match at {
            0 => 1,
            1 => self.tree.directory(id)?.from(FIRST).map(|(place, ..)| place).absent(Absent::Empty, END),
            _ => self.tree.directory(id)?.after(at),
        })
    }

    /// 開いたディレクトリの位置を、今の名前の次へ進める。
    ///
    /// # 契約
    /// - 前: 直前の [`Files::listed`] が名前を返した @caller
    /// - 拒む: [`Files::listed`] と同じ
    /// - 後: 位置は [`Files::after`] の答え @test(listing_matches_linux)
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<(), Failure>)]
    pub fn pass(&mut self, fd: i32) -> Answer<()> {
        let next = self.after(fd)?;
        self.table.description_mut(fd)?.offset = next;
        Ok(())
    }
}
