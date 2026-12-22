//! 繰り返さない文字列命令 (MOVS・CMPS・STOS・LODS・SCAS) の持ち上げ。REP・REPNE つきは一つの命令が回数だけ読み書きするので
//! 持ち上げない ([`crate::support::Unlifted::Str`])。

use sake_cpu::inst::{AddrSize, Rep, Seg, StrOp};
use sake_cpu::{Flags, Reg, RegRef, Width};

use super::Exec;
use crate::ir::{Bin, Value};

impl Exec<'_> {
    /// 繰り返さない文字列命令。
    ///
    /// # 契約
    /// - 後: rep が None なら、参照実行器と同じ文字列命令 `op` を一回 (読み出し、書き込みか累算器か SUB のフラグ、DF の向きに進めた ESI・EDI) 写して `true`。繰り返すなら何も足さず `false` @test(lifted_string_instructions_match_the_reference)
    /// - 変える: self.b, self.next, self.store, self.flags
    #[flux_rs::spec(fn(&mut Self, StrOp, Width, Rep, Seg, AddrSize) -> bool)]
    pub(super) fn string(&mut self, op: StrOp, width: Width, rep: Rep, seg: Seg, addr: AddrSize) -> bool {
        if rep != Rep::None {
            return false;
        }
        let (si, di) = (addr.reg(Reg::Esi), addr.reg(Reg::Edi));
        let accumulator = RegRef::accumulator(width);
        match op {
            StrOp::Movs => {
                let value = self.source(width, seg, si);
                let to = self.old_part(di);
                self.stage(width, to, value);
            }
            StrOp::Stos => {
                let value = self.old_part(accumulator);
                let to = self.old_part(di);
                self.stage(width, to, value);
            }
            StrOp::Lods => {
                let value = self.source(width, seg, si);
                self.set_part(accumulator, value);
            }
            StrOp::Cmps => {
                let a = self.source(width, seg, si);
                self.scan(width, a, di);
            }
            StrOp::Scas => {
                let a = self.old_part(accumulator);
                self.scan(width, a, di);
            }
        }
        // 進める量: DF = 0 なら幅、1 なら −幅。
        let down = self.b.bin_c(Bin::And, self.flags.old(), Flags::DF);
        let forward = self.b.c(width.bytes());
        let backward = self.b.c(width.bytes().wrapping_neg());
        let step = self.b.select(down, backward, forward);
        let (uses_esi, uses_edi) = op.pointers();
        for (at, uses) in [(si, uses_esi), (di, uses_edi)] {
            if uses {
                let before = self.old_part(at);
                let after = self.b.bin(Bin::Add, before, step);
                self.set_part(at, after);
            }
        }
        true
    }

    /// セグメント `seg` の中の `si` の指す所から読んだ幅 `width` の値。
    ///
    /// # 契約
    /// - 後: 番地 (セグメントの基底 + `si` の部分の値) からの読み出しを足し、その値
    /// - 変える: self.b
    #[flux_rs::spec(fn(&mut Self, Width, Seg, RegRef) -> Value)]
    fn source(&mut self, width: Width, seg: Seg, si: RegRef) -> Value {
        let base = self.segment(seg);
        let offset = self.old_part(si);
        let addr = self.b.bin(Bin::Add, base, offset);
        self.b.load(width, addr)
    }

    /// 値 `a` と `di` の指す所の値を比べる。
    ///
    /// # 契約
    /// - 後: `di` の部分の値の番地からの読み出しを足し、フラグを `a` からその値を引く SUB のものにする
    /// - 変える: self.b, self.flags
    #[flux_rs::spec(fn(&mut Self, Width, Value, RegRef) -> ())]
    fn scan(&mut self, width: Width, a: Value, di: RegRef) {
        let at = self.old_part(di);
        let b = self.b.load(width, at);
        self.flags.compare(self.b, width, a, b);
    }
}
