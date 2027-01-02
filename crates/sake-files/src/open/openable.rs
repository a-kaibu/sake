//! 在るものを開いてよいかの確かめと、名前の指す所だけを開いた記述子に答えること。

use crate::tree::mounts::Spot;
use std::borrow::Cow;

use super::{Create, LastLink, Open};
use crate::Device;
use crate::store::Store;
use crate::table::{Access, Opened, Target};
use crate::tree::{Body, NodeId, READ, WRITE};
use crate::{Answer, Files, Manner, Refusal};
use crate::shown::Kind;

impl<S: Store> Files<S> {
    /// 在るものを、頼まれた向きに開いてよいか。
    pub(crate) fn openable(&self, id: NodeId, how: Open) -> Answer<()> {
        let write = how.access.writes() || how.truncate;
        match self.tree.kind(id)? {
            Kind::Directory if write || (self.rules.manner == Manner::Linux && how.create != Create::No) => return Err(Refusal::IsDirectory.into()),
            Kind::File | Kind::Link | Kind::Device(_) | Kind::Fifo | Kind::Socket if how.directory => return Err(Refusal::NotDirectory.into()),
            Kind::Link if how.link == LastLink::Refuse => return Err(Refusal::TooManyLinks.into()),
            Kind::Directory | Kind::File | Kind::Link | Kind::Device(_) | Kind::Fifo | Kind::Socket => {}
        }
        // (名前の指す所を開くだけなら、そのものの権限は要らない)
        if how.access == Access::Path {
            return Ok(());
        }
        let read = if how.access.reads() { READ } else { 0 };
        self.tree.permit(id, self.own, if write { read | WRITE } else { read })?;
        // (`dmesg_restrict` は 1: 権限の bit が許しても、読むのは特権の利用者だけ)
        if how.access.reads() && self.tree.kind(id)? == Kind::Device(Device::KernelLog) {
            return Err(Refusal::NotPermitted.into());
        }
        if write { self.idle(id) } else { Ok(()) }
    }

    /// `spot` を通った繋ぎの旗も合わせて、`how` で開いてよいか。装置と FIFO とソケットは、読み取り専用でも書ける。
    pub(crate) fn openable_through(&self, spot: Spot, how: Open) -> Answer<()> {
        let flags = self.tree.mounts.flags(spot.mount);
        let kind = self.tree.kind(spot.node)?;
        // (内容を捨てる開き方は権限より先に、書くだけの開き方は権限の後で断る)
        let writes = kind == Kind::File && flags.read_only && how.access != Access::Path;
        if writes && how.truncate {
            return Err(Refusal::ReadOnly.into());
        }
        if flags.nodev && matches!(kind, Kind::Device(_)) && how.access != Access::Path {
            return Err(Refusal::Denied.into());
        }
        self.openable(spot.node, how)?;
        if writes && how.access.writes() { Err(Refusal::ReadOnly.into()) } else { Ok(()) }
    }

    /// 記述子の向きと状態の旗。名前の指す所だけを開いた記述子も答える。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 開いたときのもの @test(processes_behave_like_linux)
    pub fn flags_of(&self, fd: i32) -> Answer<Opened> {
        Ok(self.table.located(fd)?.opened)
    }

    /// 記述子の指すシンボリックリンクの指す名前 (空の名前の `readlinkat`)。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、リンクを指していなければ `Refusal::NoEntry`
    /// - 後: 作ったときのバイト列 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.tree — Linux で、読んだ時刻だけ
    pub fn link_target_open(&mut self, fd: i32) -> Answer<Cow<'_, [u8]>> {
        let Target::Node(id) = self.table.located(fd)?.target else { return Err(Refusal::NoEntry.into()) };
        if !matches!(self.tree.node(id)?.body, Body::Link(_)) {
            return Err(Refusal::NoEntry.into());
        }
        if self.rules.manner == Manner::Linux {
            self.tree.accessed(id, self.rules.reading)?;
        }
        match &self.tree.node(id)?.body {
            Body::Link(to) => Ok(Cow::Borrowed(to)),
            Body::Magic(_) | Body::File | Body::Directory(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) | Body::Namespace(_) => Err(Refusal::NoEntry.into()),
        }
    }
}
