//! 記述子の受け渡し (`SCM_RIGHTS`)。

use crate::store::Store;
use crate::{Answer, Case, Failure, Files};

/// 読んだ内容に添えて届いた、開いたもの。[`Files::install_carried`] か [`Files::release`] で片付ける。
#[derive(Debug, Default)]
#[must_use = "届いた開いたものは、記述子に置くか放す"]
pub struct Carried(Vec<u64>);

impl Carried {
    /// 何も届いていないか。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// 届いたものを記述子に置いた結果。
#[derive(Debug, PartialEq, Eq)]
pub struct Installed {
    /// 置いた記述子。届いた順。
    pub fds: Vec<i32>,
    /// 置き切れずに放したものがある (`MSG_CTRUNC`)。
    pub truncated: bool,
}

impl<S: Store> Files<S> {
    /// 記述子 `fds` を `data` に添えて、流れのソケット `fd` の相手へ送る。内容が空なら、何も届かない。
    ///
    /// # 契約
    /// - 拒む: つながった流れのソケットでなければ `Failure::Unmeasured`、開いていない記述子があれば `Refusal::BadDescriptor`、
    ///   送れなければ [`Files::write`] と同じ
    ///   返すのは入った長さ ([`Files::socket_send`] と同じ) @test(processes_behave_like_linux)
    pub fn send_carrying(&mut self, fd: i32, data: &[u8], fds: &[i32]) -> Answer<usize> {
        let id = self.table.paired(fd).ok_or(Failure::Unmeasured(Case::MessagePeer))?;
        let sent = self.table.send_carrying(id, data, fds);
        self.sent_to_peer(id, data.len(), sent)
    }

    /// つながった流れのソケット `fd` から相手へ送り、入った長さを返す。
    ///
    /// # 契約
    /// - 拒む: つながった流れのソケットでなければ `Failure::Unmeasured`、送る向きが閉じているか相手が受けなければ
    ///   `Refusal::NoReader`、内容があって一つも入らなければ `Refusal::WouldBlock`
    /// - 後: 相手が読める @test(processes_behave_like_linux)
    pub fn socket_send(&mut self, fd: i32, data: &[u8]) -> Answer<usize> {
        let id = self.table.paired(fd).ok_or(Failure::Unmeasured(Case::MessagePeer))?;
        let sent = self.table.pairs_mut().send(id, data).map_err(Failure::from);
        let sent = self.sent_to_peer(id, data.len(), sent)?;
        if sent > 0 {
            self.table.description_mut(fd)?.opened.written = true;
        }
        Ok(sent)
    }

    /// 流れのソケット `id` が `asked` バイトを送った結果 `sent` を、相手に知らせる。入り切らなければ、空きができた時に知らせる。
    fn sent_to_peer(&mut self, id: u64, asked: usize, sent: Answer<usize>) -> Answer<usize> {
        if !matches!(sent, Ok(count) if count == asked) {
            self.table.starve(id);
        }
        let sent = sent?;
        // (何も送らなければ、相手は起きない)
        if sent > 0 {
            self.table.stir_peer(id, crate::table::READABLE_NOW);
            self.table.alert_peer(id, crate::terminal::Waking::Input);
        }
        Ok(sent)
    }

    /// つながった流れのソケット `fd` から読み、添えて届いた開いたものも受け取る。
    ///
    /// # 契約
    /// - 拒む: つながった流れのソケットでなければ `Failure::Unmeasured`、読めなければ [`Files::read`] と同じ
    /// - 後: 読んだ長さと届いたもの @test(processes_behave_like_linux)
    pub fn read_carrying(&mut self, fd: i32, out: &mut [u8]) -> Answer<(usize, Carried)> {
        let id = self.table.paired(fd).ok_or(Failure::Unmeasured(Case::MessagePeer))?;
        let taken = self.table.take_carrying(id, out)?;
        self.table.drained(id, taken.count);
        Ok((taken.count, Carried(taken.carried)))
    }

    /// 次に読む内容が、開いたものを運んでいるか。
    #[must_use]
    pub fn carries(&self, fd: i32) -> bool {
        self.table.paired(fd).is_some_and(|id| self.table.pairs().front_carries(id))
    }

    /// 届いたものを、空いている記述子に `most` 個まで置く。残りは放す。
    ///
    /// # 契約
    /// - 後: 置いた記述子は、届いたものを指す。記述子の上限で置けないものと `most` を超えるものは放し、`truncated`
    ///   @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self — 放したものの片付けで、置き場所が失敗する
    pub fn install_carried(&mut self, carried: Carried, most: usize, close_on_exec: bool) -> Answer<Installed> {
        let mut installed = Installed { fds: Vec::new(), truncated: false };
        for id in carried.0 {
            let fd = if installed.fds.len() < most && !installed.truncated { self.table.install(id, close_on_exec) } else { None };
            if let Some(fd) = fd {
                installed.fds.push(fd);
            } else {
                installed.truncated = true;
                self.table.orphan([id]);
            }
        }
        self.discard_released()?;
        Ok(installed)
    }

    /// 届いたものを受け取らずに放す (`read` と、補助の内容の置き場の無い受け)。
    ///
    /// # 契約
    /// - 後: 持つものが一つ減り、無くなれば片付く @test(processes_behave_like_linux)
    pub fn release(&mut self, carried: Carried) -> Answer<()> {
        self.table.orphan(carried.0);
        self.discard_released()
    }

    /// 受け手の無くなった開いたものを片付ける。
    pub(crate) fn discard_orphaned(&mut self) -> Answer<()> {
        while let Some(id) = self.table.take_orphaned() {
            if let Some(ended) = self.table.drop_holder(id)? {
                self.ended(ended)?;
            }
        }
        Ok(())
    }
}
