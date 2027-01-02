//! `/proc/<番号>/mem` への読み書きを、全てのプロセスを持つ側への頼みにする。

use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::uring::Direction;

use crate::calls::{Call, FileCall, Piece, RemoteAccess, Service, ToldRead};
use crate::calls::files::failure;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// `call` が `/proc/<番号>/mem` の記述子の読み書きなら、その頼み。
    ///
    /// # 契約
    /// - 拒む: 開いた向きと合わなければ EBADF、負の位置は EINVAL、並びは [`Service::pieces`] と同じ
    /// - 後: 他の呼び出しと記述子は `None` @test(proc_memory_behaves_like_linux)
    pub(in crate::calls) fn remote_access(&mut self, call: Call, arguments: [u64; 6]) -> Result<Option<RemoteAccess>, Failure> {
        let [first, second, third, fourth, fifth, _] = arguments;
        let placed = matches!(call, Call::File(FileCall::ReadAt | FileCall::WriteAt));
        let direction = if matches!(call, Call::Read | Call::ReadVector | Call::File(FileCall::ReadAt)) {
            Direction::Read
        } else if matches!(call, Call::Write | Call::WriteVector | Call::File(FileCall::WriteAt)) {
            Direction::Write
        } else {
            return Ok(None);
        };
        let fd = low32(first).cast_signed();
        let Some(space) = self.disk.files.address_space(fd) else { return Ok(None) };
        let at = if placed { Some(self.abi.position([fourth, fifth])) } else { None };
        if at.is_some_and(|at| at < 0) {
            return Err(Errno::Invalid.into());
        }
        let usable = match direction {
            Direction::Read => space.access.reads(),
            Direction::Write => space.access.writes(),
        };
        if !usable {
            return Err(Errno::BadDescriptor.into());
        }
        let pieces: Vec<Piece> = if matches!(call, Call::ReadVector | Call::WriteVector) {
            self.pieces(low32(first), second, third)?
        } else {
            self.reach(&[(second, third)])?;
            vec![(second, third)]
        };
        Ok(Some(RemoteAccess { fd, pieces, at, direction }))
    }

    /// `call` が、内容を OS の層が作るファイルの記述子の `pread` なら、その読み込み。
    ///
    /// # 契約
    /// - 拒む: 読めない向きなら EBADF、負の位置は EINVAL
    /// - 後: 今の位置は変わらない読み込み。他の呼び出しと記述子は `None` @test(proc_memory_behaves_like_linux)
    pub(in crate::calls) fn positioned_told(&self, call: Call, arguments: [u64; 6]) -> Result<Option<ToldRead>, Failure> {
        let [first, second, third, fourth, fifth, _] = arguments;
        if !matches!(call, Call::File(FileCall::ReadAt)) {
            return Ok(None);
        }
        let fd = low32(first).cast_signed();
        let Some(told) = self.disk.files.told(fd) else { return Ok(None) };
        let from = self.abi.position([fourth, fifth]);
        let from = u64::try_from(from).map_err(|_| Errno::Invalid)?;
        if !self.disk.files.opened(fd).map_err(failure)?.access.reads() {
            return Err(Errno::BadDescriptor.into());
        }
        self.reach(&[(second, third)])?;
        Ok(Some(ToldRead { fd, told, from, at: second, count: third, advances: false }))
    }
}
