//! 後で確定する書き込みと、命令の前の値の控え。

use sake_num::{Absent, Clamped, OrAbsent as _};
use crate::inst::Trap;
use crate::state::Width;
use sake_isa::Bus;
use crate::exec::{Exit};

/// 一つの命令がメモリへ行う、ただ一度の書き込み。
#[derive(Clone, Copy, Debug)]
pub(in crate::exec) struct Store {
    pub(in crate::exec) addr: u32,
    pub(in crate::exec) bytes: [u8; 32],
    pub(in crate::exec) len: u8,
    /// 書くバイトの印 (ビット i が 1 なら `bytes[i]` を書く)。MASKMOVDQU の他は全て 1。
    pub(in crate::exec) mask: u32,
}

impl Store {
    /// 書く (印の立つバイトの続きごとに一度)。
    pub(in crate::exec) fn write<B: Bus>(&self, bus: &mut B) -> Result<(), Exit> {
        let data = self.bytes.get(..usize::from(self.len)).absent(Absent::PastEnd, &self.bytes);
        if self.mask == u32::MAX {
            return bus.store(self.addr, data).map_err(Exit::Fault);
        }
        let mut at = 0usize;
        while at < data.len() {
            let selected = |i: usize| u32::try_from(i).is_ok_and(|i| self.mask.checked_shr(i).is_some_and(|bits| bits & 1 != 0));
            if !selected(at) {
                at += 1;
                continue;
            }
            let start = at;
            while at < data.len() && selected(at) {
                at += 1;
            }
            let addr = self.addr.wrapping_add(u32::clamped(start));
            bus.store(addr, data.get(start..at).absent(Absent::PastEnd, &[])).map_err(Exit::Fault)?;
        }
        Ok(())
    }

    /// `addr` へ幅 `width` の `value` (小さい順) を書く書き込み。
    pub(in crate::exec) const fn value(addr: u32, width: Width, value: u32) -> Self {
        let mut bytes = [0; 32];
        let [b0, b1, b2, b3] = value.to_le_bytes();
        bytes[0] = b0;
        bytes[1] = b1;
        bytes[2] = b2;
        bytes[3] = b3;
        let len = match width {
            Width::W8 => 1,
            Width::W16 => 2,
            Width::W32 => 4,
        };
        Store { addr, bytes, len, mask: u32::MAX }
    }

    /// `data` (32 バイトまで。超えた分は書かない) を `addr` から書く。
    pub(in crate::exec) fn bytes(addr: u32, data: &[u8]) -> Store {
        let mut bytes = [0; 32];
        let len = data.len().min(bytes.len());
        if let (Some(to), Some(from)) = (bytes.get_mut(..len), data.get(..len)) {
            to.copy_from_slice(from);
        }
        Store { addr, bytes, len: u8::clamped(len), mask: u32::MAX }
    }
}

/// FNSAVE・FXSAVE の像の書き込み。像は [`Store`] に入らないので、書くときに命令の前の状態から作る。
#[derive(Clone, Copy, Debug)]
pub(in crate::exec) enum Saved {
    /// FNSAVE の形 `layout` の x87 の像。
    X87 {
        /// 番地。
        addr: u32,
        /// 形。
        layout: crate::inst::x87::Layout,
    },
    /// FXSAVE の像 (x87 と SSE)。
    Fx {
        /// 番地 (16 の倍数)。
        addr: u32,
    },
}

/// MMX の命令の書き込みが失敗したときにも残る、x87 から MMX の状態への移り (Intel の実機で測った振る舞い:
/// checks/x86-oracle の mmx_faults_keep_the_measured_transition)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::exec) enum StoreFault {
    /// TOP だけが 0 になる (MOVD m32, mm・MOVQ m64, mm・MOVNTQ)。
    Top,
    /// TOP が 0 になり、全てのレジスタが空きでなくなる (MASKMOVQ)。
    Enter,
}

/// 命令の後に起こすトラップと、書き込み。
pub(in crate::exec) struct Done {
    pub(in crate::exec) store: Option<Store>,
    pub(in crate::exec) saved: Option<Saved>,
    pub(in crate::exec) after: Option<Trap>,
    /// 書き込みが失敗したときにも残る x87 の状態の変化 (MMX の書き込みの命令だけ)。
    pub(in crate::exec) fault: Option<StoreFault>,
}

impl Done {
    pub(in crate::exec) const NOTHING: Done = Done { store: None, saved: None, after: None, fault: None };

    /// 書き込み `store` だけをして、後のトラップの無い完了。
    pub(in crate::exec) const fn store(store: Option<Store>) -> Done {
        Done { store, saved: None, after: None, fault: None }
    }

    /// FNSAVE・FXSAVE の像の書き込み `saved` だけをして、後のトラップの無い完了。
    pub(in crate::exec) const fn saved(saved: Saved) -> Done {
        Done { store: None, saved: Some(saved), after: None, fault: None }
    }
}
