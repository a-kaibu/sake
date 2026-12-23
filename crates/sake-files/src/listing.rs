//! 開いたディレクトリの列挙。

use crate::directory::{END, FIRST};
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

impl<S: Store> Files<S> {
    /// 列挙する、開いたディレクトリ。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、ディレクトリでなければ `Refusal::NotDirectory`、消されていれば `Refusal::NoEntry`、macOS なら `Failure::Unmeasured`
    /// - 後: 木の中の番号と、今の位置
    /// - 順序: 種類を、消されたかより先に確かめる
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&Self, i32) -> Result<(NodeId, i64), Failure>)]
    fn listing(&self, fd: i32) -> Answer<(NodeId, i64)> {
        match self.rules.manner {
            Manner::Xnu => return Err(Failure::Unmeasured(Case::Listing)),
            Manner::Linux => {}
        }
        let description = self.table.description(fd)?;
        let id = match description.target {
            Target::Node(id) => id,
            Target::PipeRead(_) | Target::PipeWrite(_) | Target::Outside(_) => return Err(Refusal::NotDirectory.into()),
        };
        self.tree.directory(id)?;
        self.tree.plain(id)?;
        if self.tree.is_nameless(id)? { Err(Refusal::NoEntry.into()) } else { Ok((id, description.offset)) }
    }

    /// 開いたディレクトリの、今の位置の名前。位置をその名前に合わせるが、次へは進めない ([`Files::pass`])。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、ディレクトリでなければ `Refusal::NotDirectory`、消されていれば `Refusal::NoEntry`、macOS なら `Failure::Unmeasured`
    /// - 後: `.`、`..`、付けたのが新しい順の名前。残りが無ければ `None` で、位置は終わり @test(listing_matches_linux)
    /// - 変える: self.table
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<Option<Listed>, Failure>)]
    pub fn listed(&mut self, fd: i32) -> Answer<Option<Listed>> {
        let (id, at) = self.listing(fd)?;
        let (place, name, node) = match at {
            0 => (0, &b"."[..], id),
            1 => (1, &b".."[..], self.tree.parent(id)?),
            END => return Ok(None),
            _ => {
                let Some((place, name, node)) = self.tree.directory(id)?.from(at) else {
                    self.table.description_mut(fd)?.offset = END;
                    return Ok(None);
                };
                (place, name.bytes(), node)
            }
        };
        let listed = Listed { name: name.into(), number: node.get(), kind: self.tree.kind(node)?, place };
        self.table.description_mut(fd)?.offset = place;
        Ok(Some(listed))
    }

    /// 開いたディレクトリの、今の名前の次の位置。
    ///
    /// # 契約
    /// - 前: 直前の [`Files::listed`] が名前を返した @caller
    /// - 拒む: [`Files::listed`] と同じ
    /// - 後: 次の名前の位置。残りが無ければ終わりの位置 @test(listing_matches_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&Self, i32) -> Result<i64, Failure>)]
    pub fn after(&self, fd: i32) -> Answer<i64> {
        let (id, at) = self.listing(fd)?;
        Ok(match at {
            0 => 1,
            1 => self.tree.directory(id)?.from(FIRST).map_or(END, |(place, ..)| place),
            _ => self.tree.directory(id)?.after(at),
        })
    }

    /// 開いたディレクトリの位置を、今の名前の次へ進める。
    ///
    /// # 契約
    /// - 前: 直前の [`Files::listed`] が名前を返した @caller
    /// - 拒む: [`Files::listed`] と同じ
    /// - 後: 位置は [`Files::after`] の答え @test(listing_matches_linux)
    /// - 変える: self.table
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<(), Failure>)]
    pub fn pass(&mut self, fd: i32) -> Answer<()> {
        let next = self.after(fd)?;
        self.table.description_mut(fd)?.offset = next;
        Ok(())
    }
}
