//! process_vm_readv・process_vm_writev の引数。写すのは、全てのプロセスを持つ側。

use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_guestmem::region::Region;

use crate::calls::{Outcome, PeerMemory, Request, Service};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;
use super::{VECTOR_LIMIT, asked};

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 他のプロセスのメモリを写す呼び出し。`write` なら自分から相手へ写す。
    ///
    /// # 契約
    /// - 拒む: 旗があるか、並びの個数が 1024 を超えるか、長さが符号つきの `long` に収まらなければ EINVAL、並びに触れられないか自分の範囲が利用者の番地の終わりを越えれば EFAULT
    /// - 後: 写す長さが 0 なら、相手を調べずに 0。他は実行の側への頼み @test(ptrace_behaves_like_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, &Request, bool) -> Result<Outcome, Failure>)]
    pub(in crate::calls) fn peers(&mut self, request: &Request, write: bool) -> Result<Outcome, Failure> {
        let [process, local_at, local_count, remote_at, remote_count, flags] = request.arguments;
        if flags != 0 {
            return Err(Errno::Invalid.into());
        }
        let local = self.ranges(local_at, low32(local_count))?;
        if asked(&local) == 0 {
            return Ok(Outcome::Answer(0));
        }
        // (相手の側の個数は、64 ビットのまま確かめる。範囲は相手の番地なので、ここでは確かめない)
        if remote_count > u64::from(VECTOR_LIMIT) {
            return Err(Errno::Invalid.into());
        }
        let remote = self.table(remote_at, low32(remote_count))?;
        if asked(&remote) == 0 {
            return Ok(Outcome::Answer(0));
        }
        Ok(Outcome::Peer(PeerMemory { process: self.target(low32(process)), local, remote, write }))
    }
}
