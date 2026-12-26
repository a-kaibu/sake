//! 互換層のメモリアクセスの速い道: 翻訳したコードと同じ速い経路の表 (kome の SoftTlb) で読み書きし、外れた
//! 頁は基準の経路でたどった後で表に載せる。

use kome::Access;
use kome::ProcessId;

use super::table::{Table, Word};
use super::{Backings, Memory, MemoryBroken, PAGE, PAGE_LAST, Transfer};
use crate::guest::len64;
use sake_cpu::exec;
use sake_guestmem::backing::Filled;

/// 速い経路の表が一つのアクセスで引く頁の数の上限 (それより長い範囲は基準の経路でたどる)。
const TABLE_PAGES: usize = 2;

/// プロセス `process` の速い経路の表 (まだ作っていなければ `None`)。
fn table_for_access<W: Word>(backings: &Backings, process: ProcessId) -> Option<&Table<W>> {
    W::table(&backings.tlbs, process)
}

/// CPU のアクセスの種類を kome のアクセスの種類にする。
///
/// # 契約
/// - 後: 同じ種類の kome のアクセス @test(faults_end_with_the_same_signal_as_linux)
#[must_use]
pub const fn wanted(access: exec::Access) -> Access {
    match access {
        exec::Access::Read => Access::Read,
        exec::Access::Write => Access::Write,
        exec::Access::Execute => Access::Execute,
    }
}

impl Memory<'_> {
    /// 表を (無ければ作って) 引き、アドレス `addr` の頁を `access` の側に載せられれば載せる。
    ///
    /// 篩型で絞らない: どのアドレスでも呼べる (載せられない頁は遅い経路のまま)。
    #[flux_rs::sig(fn(&mut Self, addr: u64, access: Access) -> Filled)]
    pub(super) fn fill_table<W: Word>(&mut self, addr: u64, access: Access) -> Filled {
        let Backings { tlbs, layout, code, .. } = &mut *self.backings;
        if !tlbs.make::<W>(self.process) {
            return Filled::Any;
        }
        let Some(tlb) = W::table_mut(tlbs, self.process) else { return Filled::Any };
        tlb.fill(self.kernel, layout, code, kome::GuestAddr::new(addr), access)
    }

    /// 速い経路の表 (翻訳したコードと同じ表) で、`addr` から `len` バイトの全ての頁が `access` で当たれば、
    /// 頁ごとに `transfer` を行って真。一つでも当たらなければ何もせずに偽 (呼ぶ側が基準の経路でたどる)。
    ///
    /// 表の書き込みの側は、基準の経路で一度書いた頁 (書くまでの写しを外し終えた頁) で翻訳したコードの無い頁
    /// にしか当たらない (kome の SoftTlb::fill)。翻訳したコードの書き込みと同じく、書き込みの数を数えなくてよい。
    ///
    /// # 契約
    /// - 拒む: 長さ 0、表が無い、実行のためのアクセス、範囲が TABLE_PAGES 頁を越える、範囲のどこかが当たらない、番地の幅を越える、または書く前の内容を記録する間の書き込みなら偽 (何も変えない) @test(accesses_are_whole_or_change_nothing) @test(a_copy_on_write_view_takes_every_write_once_and_keeps_the_original)
    /// - 後: 範囲の全ての頁が当たれば、各頁の部分を表が指す線形領域の位置で確かめるか読むか書いて真。領域がその位置を読み書きできなければ障害を覚えて真 @test(accesses_are_whole_or_change_nothing)
    /// - 変える: self.broken, self.region, transfer
    ///
    /// 篩型で絞らない: どのアドレスと長さでも呼べる (表で済まない範囲は偽を返して基準の経路に回す)。
    /// - 失敗: 何も変えない
    /// - 順序: 全ての頁が当たるのを確かめてから読み書きする
    #[flux_rs::sig(fn(&mut Self, addr: u64, len: usize, access: Access, transfer: &mut Transfer) -> bool)]
    pub(super) fn through_table<W: Word>(&mut self, addr: u64, len: usize, access: Access, transfer: &mut Transfer<'_>) -> bool {
        if len == 0 || addr.checked_add(len64(len).saturating_sub(1)).is_none_or(|last| last > W::LAST) {
            return false;
        }
        // 書く前の内容を記録する間 (書き込み時の複製を見せたプロセス) の書き込みは、記録する基準の経路でたどる。表から書くと
        // [`Memory::roll_back`] が戻せず、やり直しで同じ書き込みが二度当たる。
        if self.journal.is_some() && matches!(transfer, Transfer::Store(_)) {
            return false;
        }
        let Some(table) = table_for_access::<W>(self.backings, self.process) else { return false };
        // 頁ごとの (線形領域の位置、範囲の中の位置、バイト数)。初めに全ての頁を引いてから読み書きする。
        let mut pieces = [(0u64, 0usize, 0usize); TABLE_PAGES];
        let mut done = 0usize;
        for piece in &mut pieces {
            if done >= len {
                break;
            }
            // 範囲は番地の幅に収まると確かめたので、`at` も収まる。
            let at = addr.saturating_add(len64(done));
            let Ok(room) = usize::try_from(PAGE.bytes().saturating_sub(at & PAGE_LAST)) else { return false };
            let Some(position) = table.lookup(kome::GuestAddr::new(at), access) else { return false };
            let bytes = room.min(len.saturating_sub(done));
            *piece = (position, done, bytes);
            done = done.saturating_add(bytes);
        }
        if done < len {
            return false;
        }
        let mut moved = true;
        for (position, from, bytes) in pieces {
            if bytes != 0 && moved {
                moved = self.move_piece(transfer, position, from, bytes);
            }
        }
        if !moved {
            self.broken.get_or_insert(MemoryBroken::TableOutsideRegion);
        }
        true
    }

    /// 基準の経路で行ったアクセスの範囲の初めと終わりの頁を、速い経路の表に載せる (翻訳したコードが表を
    /// 外したときと同じ。次から同じ頁へのアクセスは表で済む)。
    ///
    /// # 契約
    /// - 後: 範囲の初めと終わりの頁を、表に載せられれば載せる @test(accesses_are_whole_or_change_nothing)
    /// - 変える: self.backings
    ///
    /// 篩型で絞らない: どのアドレスと長さでも呼べる (載せられない頁は遅い経路のまま)。
    #[flux_rs::sig(fn(&mut Self, addr: u64, len: usize, write: bool))]
    pub(super) fn remember<W: Word>(&mut self, addr: u64, len: usize, write: bool) {
        if len == 0 {
            return;
        }
        let access = if write { Access::Write } else { Access::Read };
        self.fill_table::<W>(addr, access);
        // 番地の幅を越えた先には何も無い (基準の経路が拒んでいる) ので、終わりの頁は幅の中でだけ載せる。
        let last = addr.saturating_add(len64(len)).saturating_sub(1);
        if (last & !PAGE_LAST) != (addr & !PAGE_LAST) && last <= W::LAST {
            self.fill_table::<W>(last, access);
        }
    }

    /// 範囲の中の位置 `from` から `bytes` バイトを、線形領域の位置 `position` で確かめるか読むか書く。
    ///
    /// # 契約
    /// - 拒む: 範囲が転送の切れ端の外か、領域がその位置を読み書きできなければ偽
    /// - 後: 確かめるだけなら真。読むなら領域から切れ端へ、書くなら切れ端から領域へ写して真 @test(accesses_are_whole_or_change_nothing)
    /// - 変える: self.region, transfer
    ///
    /// 篩型で絞らない: どの位置と長さでも呼べる (切れ端の外は偽を返す)。
    #[flux_rs::sig(fn(&mut Self, &mut Transfer, position: u64, from: usize, bytes: usize) -> bool)]
    fn move_piece(&mut self, transfer: &mut Transfer<'_>, position: u64, from: usize, bytes: usize) -> bool {
        let until = from.saturating_add(bytes);
        match transfer {
            Transfer::Probe => true,
            Transfer::Load(out) => match out.get_mut(from..until) {
                Some(target) => self.region.read(position, target),
                None => false,
            },
            Transfer::Store(data) => match data.get(from..until) {
                Some(source) => self.region.write(position, source),
                None => false,
            },
        }
    }
}
