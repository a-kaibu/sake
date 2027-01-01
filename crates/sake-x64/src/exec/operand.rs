//! 命令のオペランドの読み書き。

use super::*;

/// `read` が埋める幅 `width` のバイトを、小さい順の値にする。
pub(super) fn widened<E>(width: Width, read: impl FnOnce(&mut [u8]) -> Result<(), E>) -> Result<u64, E> {
    let mut bytes = [0; 8];
    let out = match width {
        Width::W8 => &mut bytes[..1],
        Width::W16 => &mut bytes[..2],
        Width::W32 => &mut bytes[..4],
        Width::W64 => &mut bytes[..],
    };
    read(out)?;
    Ok(u64::from_le_bytes(bytes))
}

impl<B: Bus<Addr64>> Ctx<'_, B> {
    /// 命令のメモリの読み出しは全てここを通る。
    ///
    /// CPU は、書き戻す命令の読み出しで書き込みの許しも調べる。だから二つの頁に跨り、読むだけの頁の次の頁が無いときは、
    /// 次の頁でなく、読むだけの頁への書き込みの失敗を報せる。
    ///
    /// # 契約
    /// - 拒む: 読めなければ `Fault`。書き戻す命令で、読めた前の部分に書けなければ、その書き込みの失敗 @test(random_instructions_match_the_cpu)
    /// - 後: `out` に `addr` からの値
    /// - 失敗: 変えうる self.bus, out — Bus の実装は失敗の理由を控えてよい。ゲストのメモリは、書けるかを確かめるために同じ値を書くことがあるが、値は変わらない
    #[flux_rs::spec(fn(&mut Self, Addr64, &mut [u8]) -> Result<(), Exit>)]
    pub(super) fn load_bytes(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), Exit> {
        let Err(fault) = self.bus.load(addr, out) else { return Ok(()) };
        if self.updates
            && fault.addr != addr
            && let Ok(before) = usize::try_from(fault.addr.get().wrapping_sub(addr.get()))
            && let Some(front) = out.get_mut(..before)
        {
            self.bus.load(addr, front).map_err(Exit::Fault)?;
            self.bus.store(addr, front).map_err(Exit::Fault)?;
        }
        Err(Exit::Fault(fault))
    }

    /// `addr` からの幅 `width` の値 (小さい順)。
    #[flux_rs::spec(fn(&mut Self, Width, Addr64) -> Result<u64, Exit>)]
    pub(super) fn load(&mut self, width: Width, addr: Addr64) -> Result<u64, Exit> {
        widened(width, |out| self.load_bytes(addr, out))
    }

    /// 命令の前の状態での、オペランド `mem` の幅 `width` の値。
    #[flux_rs::spec(fn(&mut Self, Width, MemRef) -> Result<u64, Exit>)]
    pub(super) fn load_at(&mut self, width: Width, mem: MemRef) -> Result<u64, Exit> {
        let addr = address_of(self.old, self.next.rip, mem, width.bytes())?;
        self.load(width, addr)
    }

    /// 命令の前の状態での、場所 `place` の幅 `width` の値。
    #[flux_rs::spec(fn(&mut Self, Width, Place) -> Result<u64, Exit>)]
    pub(super) fn read(&mut self, width: Width, place: Place) -> Result<u64, Exit> {
        match place {
            Place::Reg(reg) => Ok(self.old.part(width, reg)),
            Place::Mem(mem) => self.load_at(width, mem),
        }
    }

    /// 即値ならその値を幅で切ったもの、場所ならその幅 `width` の値。
    #[flux_rs::spec(fn(&mut Self, Width, Value) -> Result<u64, Exit>)]
    pub(super) fn value(&mut self, width: Width, value: Value) -> Result<u64, Exit> {
        match value {
            Value::Place(place) => self.read(width, place),
            Value::Imm(imm) => Ok(imm & width.mask()),
        }
    }

    /// 場所へ書く。レジスタなら `next` を変え、メモリなら書き込みを返す。
    #[flux_rs::spec(fn(&mut Self, Width, Place, u64) -> Result<Option<Store>, Exit>)]
    pub(super) fn write(&mut self, width: Width, place: Place, value: u64) -> Result<Option<Store>, Exit> {
        match place {
            Place::Reg(reg) => {
                self.next.set_part(width, reg, value);
                Ok(None)
            }
            Place::Mem(mem) => Ok(Some(Store::value(address_of(self.old, self.next.rip, mem, width.bytes())?, width, value))),
        }
    }

    /// 書いた値だけで終わる命令の完了。
    #[flux_rs::spec(fn(&mut Self, Width, Place, u64) -> Result<Done, Exit>)]
    pub(super) fn put(&mut self, width: Width, place: Place, value: u64) -> Result<Done, Exit> {
        Ok(Done::store(self.write(width, place, value)?))
    }

    /// 命令の後のフラグに `update` を適用し、未定義のビットを加えた。
    pub(super) const fn flags(&mut self, update: Update) {
        self.next.flags = update.apply(self.next.flags);
        self.undefined |= update.undefined();
    }

    /// 命令の前の CF。
    pub(super) const fn carry(&self) -> bool {
        self.old.flags.any(Flags::CF)
    }

    /// スタックへ積む書き込みを作り、RSP を進める。
    #[flux_rs::spec(fn(&mut Self, Width, u64) -> Result<Store, Exit>)]
    pub(super) fn push(&mut self, width: Width, value: u64) -> Result<Store, Exit> {
        let rsp = self.next.reg(Reg::Rsp).wrapping_sub(u64::from(width.bytes()));
        let addr = reach(rsp, width.bytes(), Segment::Stack)?;
        self.next.set_reg(Reg::Rsp, rsp);
        Ok(Store::value(addr, width, value))
    }

    /// スタックから下ろし、RSP を進める。
    #[flux_rs::spec(fn(&mut Self, Width) -> Result<u64, Exit>)]
    pub(super) fn pop(&mut self, width: Width) -> Result<u64, Exit> {
        let rsp = self.next.reg(Reg::Rsp);
        let value = self.load(width, reach(rsp, width.bytes(), Segment::Stack)?)?;
        self.next.set_reg(Reg::Rsp, rsp.wrapping_add(u64::from(width.bytes())));
        Ok(value)
    }

    /// 即値の回数か、命令の前の CL (8 ビット)。
    pub(super) fn count(&self, count: Count) -> u32 {
        match count {
            Count::Imm(imm) => u32::from(imm),
            Count::Cl => {
                let [cl, ..] = self.old.reg(Reg::Rcx).to_le_bytes();
                u32::from(cl)
            }
        }
    }

    /// 分岐先の番地。
    #[flux_rs::spec(fn(&mut Self, Target) -> Result<u64, Exit>)]
    pub(super) fn target(&mut self, target: Target) -> Result<u64, Exit> {
        match target {
            Target::Direct(addr) => Ok(addr),
            Target::Indirect(place) => self.read(Width::W64, place),
        }
    }

    /// 次に実行する番地を `target` にする。
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<(), Exit>)]
    pub(super) const fn jump(&mut self, target: u64) -> Result<(), Exit> {
        if !canonical(target) {
            return Err(Exit::Trap(Trap::Protection));
        }
        self.next.rip = target;
        Ok(())
    }
}
