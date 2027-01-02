//! 時刻の名前空間の、呼んだスレッドから見た時刻と、`/proc/<番号>/timens_offsets` への書き込み。

use sake_core::host::{Clock, Console, Control};
use sake_files::Process;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::timens::{self, Offsets};
use sake_linux_core::userns::places::Asker;
use sake_mem::guest::len64;

use super::super::values::transfer;
use super::super::{Piece, Service};
use crate::calls::files::failure;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 呼んだスレッドの居る時刻の名前空間のずれ。
    fn time_offsets(&self) -> Offsets {
        self.disk.times.offsets(self.number)
    }

    /// 時計 `clock` (`None` は壁時計) の、呼んだスレッドから見た時刻 `at` の指すホストの読み。
    ///
    /// # 契約
    /// - 後: 壁時計の時刻は変わらない @test(namespaces_look_like_linux)
    pub(in crate::calls) fn host_time(&self, clock: Option<timens::Clock>, at: u64) -> u64 {
        match clock {
            Some(clock) => self.time_offsets().of(clock).host(at),
            None => at,
        }
    }

    /// 呼んだスレッドから見た、時計 `clock` の今の読み (ナノ秒)。
    pub(in crate::calls) fn shifted_now(&mut self, clock: timens::Clock) -> u64 {
        let host = self.host.now().nanos();
        self.time_offsets().of(clock).seen(host)
    }

    /// プロセス `target` の子の時刻の名前空間のずれを `pieces` で書く。塊ごとに一度の書き込みになる。
    ///
    /// # 契約
    /// - 拒む: 一つ目の塊がページ以上か形が違えば EINVAL、読めなければ EFAULT、持ち主の権限が無ければ EPERM、
    ///   時刻の範囲を出れば ERANGE、名前空間に移ったスレッドがあれば EACCES
    /// - 後: 読んだ長さの合計。位置は変わらない @test(namespaces_look_like_linux)
    /// - 失敗: 変えうる self.disk — 断られた塊の手前まで書いて止まる
    pub(in crate::calls) fn write_offsets(&mut self, target: Process, pieces: &[Piece]) -> Result<u64, Failure> {
        let mut total = 0_u64;
        for &(at, len) in pieces {
            let wanted = len64(transfer(len));
            match self.write_offset(target.0, (at, len)) {
                Ok(consumed) => {
                    total = total.saturating_add(consumed);
                    if consumed < wanted {
                        break;
                    }
                }
                Err(_) if total > 0 => break,
                Err(refused) => return Err(refused),
            }
        }
        Ok(total)
    }

    /// 一つの塊を書き、読んだ長さを返す。
    fn write_offset(&mut self, target: u32, (at, len): Piece) -> Result<u64, Failure> {
        let text = self.setting_text((at, len))?;
        let write = timens::parse(&text)?;
        let writer = Asker { process: self.process.number(), user: self.effective().user };
        if !self.disk.users.capable_in(writer, self.disk.times.owner_for_children(target)) {
            return Err(Errno::NotPermitted.into());
        }
        let now = self.host.now().nanos();
        let offsets = timens::written(self.disk.times.offsets_for_children(target), &write.lines, now)?;
        self.disk.times.set(target, offsets)?;
        self.disk.settle_time(target).map_err(failure)?;
        Ok(len64(write.consumed))
    }
}
