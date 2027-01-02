//! 記述子とは別に、開いたものを持ち続けること (終わっていない io_uring の要求は、記述子を閉じても開いたものを持つ)。

use sake_net_core::local::Ready;

use crate::store::Store;
use crate::table::Target;
use crate::{Answer, Failure, Files, Refusal};

/// 持っている開いたものの今の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holding {
    /// 待てるもの。
    Waitable(Ready),
    /// 数を数える口。
    Counter(Ready),
    /// 木の中のもの。いつも読み書きでき、待つことはできない。
    Plain(Ready),
    /// 外の口。
    Outside(u32),
    /// io_uring の輪。
    Ring(u64),
    /// epoll。
    Epoll,
}

impl<S: Store> Files<S> {
    /// 記述子 `fd` の指す開いたものの番号。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、名前の指す所だけを開いた記述子なら `Refusal::BadDescriptor`
    /// - 後: 同じ開いたものを指す記述子は同じ番号 @test(uring::rings_poll_like_linux)
    pub fn description_number(&self, fd: i32) -> Answer<u64> {
        self.table.description(fd)?;
        self.table.description_id(fd)
    }

    /// 開いたもの `id` を持つものを一つ増やす。
    ///
    /// # 契約
    /// - 拒む: そのようなものが無ければ `Failure::Broken`
    /// - 後: [`Files::unhold`] するまで、記述子を閉じても開いたものは残る @test(uring::rings_poll_like_linux)
    pub fn hold(&mut self, id: u64) -> Answer<()> {
        self.table.hold(id)
    }

    /// 記述子 `fd` の指す開いたものを、輪の登録の表に置くために持つ。放すのは [`Files::unhold`]。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、名前の指す所だけを開いた記述子か、輪なら `Refusal::BadDescriptor`
    /// - 後: 持った開いたものの番号 @test(uring::rings_use_registered_files_like_linux)
    pub fn hold_registrable(&mut self, fd: i32) -> Answer<u64> {
        if self.ring_of(fd).is_ok() {
            return Err(Refusal::BadDescriptor.into());
        }
        let description = self.description_number(fd)?;
        self.hold(description)?;
        Ok(description)
    }

    /// [`Files::hold`] した開いたものを放す。
    ///
    /// # 契約
    /// - 後: 持つものが一つ減り、無くなれば片付く @test(uring::rings_poll_like_linux)
    pub fn unhold(&mut self, id: u64) -> Answer<()> {
        self.table.unhold(id)?;
        self.discard_orphaned()
    }

    /// 持っている開いたもの `id` を指す記述子を、ゲストの見えない番号で貸し出す。貸せるのは一度に一つ。
    ///
    /// # 契約
    /// - 拒む: そのようなものが無いか、貸し出したままなら `Failure::Broken`
    /// - 後: [`Files::unlend`] するまで、番号は開いたものを指す @test(uring::rings_talk_over_sockets_like_linux)
    pub fn lend(&mut self, id: u64) -> Answer<i32> {
        self.table.lend(id)
    }

    /// [`Files::lend`] した記述子を片付ける。
    ///
    /// # 契約
    /// - 後: 開いたものを持つものが一つ減り、無くなれば片付く @test(uring::rings_talk_over_sockets_like_linux)
    pub fn unlend(&mut self) -> Answer<()> {
        self.table.unlend()?;
        self.discard_orphaned()
    }

    /// 次に開くものは、ゲストの記述子の番号を使わずに置く。記述子の数の上限にもかからない。
    ///
    /// # 契約
    /// - 後: [`Files::claim`] するまでに開いたものは、記述子として見えない @test(uring::rings_open_into_slots_like_linux)
    pub const fn divert(&mut self) {
        self.table.divert();
    }

    /// [`Files::divert`] を終える。開いたものがあれば、持って番号を返す (放すのは [`Files::unhold`])。
    ///
    /// # 契約
    /// - 後: 開いたものを指す記述子は無い @test(uring::rings_open_into_slots_like_linux)
    pub fn claim(&mut self) -> Answer<Option<u64>> {
        let claimed = self.table.claim()?;
        self.discard_orphaned()?;
        Ok(claimed)
    }

    /// 持っている開いたもの `id` の今の様子。
    ///
    /// # 契約
    /// - 拒む: そのようなものが無ければ `Failure::Broken`、空きの分からないパイプなら `Failure::Unmeasured`
    /// - 後: 種類と、待たずに読み書きできるか @test(uring::rings_poll_like_linux)
    pub fn holding(&self, id: u64) -> Answer<Holding> {
        let description = self.table.lent(id).ok_or(Failure::Broken("持っているものが無い"))?;
        Ok(match description.target {
            Target::Node(_) => Holding::Plain(self.ready_of(&description)?),
            Target::Counter(_) => Holding::Counter(self.ready_of(&description)?),
            Target::Outside(outside) => Holding::Outside(outside),
            Target::Ring(number) => Holding::Ring(number),
            Target::Watcher(_) => Holding::Epoll,
            Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Notifier(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => Holding::Waitable(self.ready_of(&description)?),
        })
    }
}
