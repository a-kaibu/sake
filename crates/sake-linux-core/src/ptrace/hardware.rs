//! x86 のデバッグレジスタ (DR0-DR7) の持つ値と、ハードウェアのブレークポイント・監視点の当たりの判断
//! (arch/x86/kernel/ptrace.c の `ptrace_set_debugreg` の答え)。
//!
//! 追う側が `struct user` の `u_debugreg` を読み書きして置き、追われるスレッドごとに持つ。スレッドやプロセスを作ると子は持たず、
//! execve で消える。PTRACE_DETACH では残る。

use crate::errno::Errno;

/// DR6 の、当たりの無いときに立っているビット。
const STATUS_RESERVED: u64 = 0xFFFF_0FF0;
/// DR6 の一命令ごとの実行のビット (BS)。
const SINGLE_STEP: u64 = 1 << 14;
/// DR7 の、スロットを有効にするビット (全 4 スロットの局所と大域)。
const ENABLES: u64 = 0xFF;
/// 番地を持つスロットの数。
const SLOTS: u64 = 4;

/// 一度の POKEUSER の書き込み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Poke {
    /// レジスタの番号 (DR0 から DR7)。
    pub index: u64,
    /// 書く値。
    pub value: u64,
}

/// 番地のある範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// 始めの番地。
    pub at: u64,
    /// バイト数。
    pub length: u64,
}

/// データのアクセスの向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch {
    /// 読み出し。
    Read,
    /// 書き込み。
    Write,
}

/// 当たったスロットの集まり (DR6 の B0-B3)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hits(u8);

impl Hits {
    /// どのスロットも当たっていない。
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// 二つの当たりを合わせる。
    ///
    /// # 契約
    /// - 後: どちらかに当たったスロット @test(sake-linux-core ptrace::hardware::tests::accesses_hit_the_slots_that_overlap)
    #[must_use]
    pub const fn merged(self, other: Hits) -> Hits {
        Hits(self.0 | other.0)
    }
}

/// 有効なスロットの見るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Watches {
    /// 命令の実行。
    Execute,
    /// 書き込み。
    Writes,
    /// 読み出しと書き込み。
    Accesses,
}

/// 有効なスロットの中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slot {
    watches: Watches,
    length: u64,
}

/// DR7 の `control` のスロット `index` が有効か (局所か大域のビット)。
const fn enabled(control: u64, index: u32) -> bool {
    (control >> index.saturating_mul(2)) & 3 != 0
}

/// DR7 の `control` のスロット `index` の欄の中身。入出力 (RW=10) と、長さのある実行は置けない。
const fn shape(control: u64, index: u32) -> Result<Slot, Errno> {
    let field = control >> index.saturating_mul(4).saturating_add(16);
    let length = match (field >> 2) & 3 {
        0 => 1,
        1 => 2,
        2 => 8,
        _ => 4,
    };
    let watches = match field & 3 {
        0 if length == 1 => Watches::Execute,
        1 => Watches::Writes,
        3 => Watches::Accesses,
        _ => return Err(Errno::Invalid),
    };
    Ok(Slot { watches, length })
}

/// スロットの、Linux が覚えている長さ。番地を書くか有効にしたことのあるスロット (ブレークポイントを作ったもの) は、無効でも
/// 欄の形と番地の揃いを確かめる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Held {
    /// 一度も使っていない。番地を書くと 1 バイトになる。
    Unused,
    /// 使ったことがある。
    Length(u64),
}

impl Held {
    /// 番地の揃いを確かめる長さ。
    const fn length(self) -> u64 {
        match self {
            Held::Unused => 1,
            Held::Length(length) => length,
        }
    }
}

/// x86 のデバッグレジスタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hardware {
    addresses: [u64; 4],
    held: [Held; 4],
    status: u64,
    control: u64,
}

impl Default for Hardware {
    fn default() -> Hardware {
        Hardware { addresses: [0; 4], held: [Held::Unused; 4], status: STATUS_RESERVED, control: 0 }
    }
}

impl Hardware {
    /// DR`index` の値。DR4 と DR5 は 0。
    ///
    /// # 契約
    /// - 後: 書いた値。DR6 は始めは 0xFFFF0FF0、DR4・DR5・範囲の外は 0 @test(sake-linux-core ptrace::hardware::tests::written_registers_read_back)
    #[must_use]
    pub const fn read(&self, index: u64) -> u64 {
        let [zero, one, two, three] = self.addresses;
        match index {
            0 => zero,
            1 => one,
            2 => two,
            3 => three,
            6 => self.status,
            7 => self.control,
            _ => 0,
        }
    }

    /// POKEUSER の書き込み `poke`。番地は `limit` より下でなければならない。
    ///
    /// # 契約
    /// - 拒む: DR4・DR5 は EIO。`limit` 以上の番地、今の長さに揃わない番地、有効なスロットか使ったことのあるスロットの入出力の形か長さのある実行か揃っていない番地は EINVAL で、何も変えない
    /// - 後: 置いた値を `read` が返す @test(sake-linux-core ptrace::hardware::tests::written_registers_read_back) @test(sake-linux-core ptrace::hardware::tests::used_slots_must_be_aligned_and_known)
    pub fn write(&mut self, poke: Poke, limit: u64) -> Result<(), Errno> {
        let mut next = *self;
        match poke.index {
            0..SLOTS => next.set_address(poke, limit)?,
            6 => next.status = poke.value,
            7 => next.set_control(poke.value)?,
            _ => return Err(Errno::Io),
        }
        *self = next;
        Ok(())
    }

    /// DR0 から DR3 の番地を置く。
    fn set_address(&mut self, poke: Poke, limit: u64) -> Result<(), Errno> {
        let at = usize::try_from(poke.index).map_err(|_| Errno::Invalid)?;
        let (Some(address), Some(held)) = (self.addresses.get_mut(at), self.held.get_mut(at)) else { return Err(Errno::Invalid) };
        let length = held.length();
        if poke.value >= limit || !poke.value.is_multiple_of(length) {
            return Err(Errno::Invalid);
        }
        (*address, *held) = (poke.value, Held::Length(length));
        Ok(())
    }

    /// DR7 を置く。
    fn set_control(&mut self, control: u64) -> Result<(), Errno> {
        for (index, (address, held)) in (0_u32..).zip(self.addresses.iter().zip(&mut self.held)) {
            if !enabled(control, index) && *held == Held::Unused {
                continue;
            }
            let slot = shape(control, index)?;
            if !address.is_multiple_of(slot.length) {
                return Err(Errno::Invalid);
            }
            *held = Held::Length(slot.length);
        }
        self.control = control;
        Ok(())
    }

    /// 有効なスロットがあるか。
    ///
    /// # 契約
    /// - 後: DR7 の有効のビットがあれば真 @test(sake-linux-core ptrace::hardware::tests::nothing_enabled_never_hits)
    #[must_use]
    pub const fn armed(&self) -> bool {
        self.control & ENABLES != 0
    }

    /// 有効なスロットのうち、`found` の言うもの。
    fn matching(&self, found: impl Fn(Slot, u64) -> bool) -> Hits {
        let bits = (0_u32..).zip(self.addresses).filter_map(|(index, address)| match shape(self.control, index) {
            Ok(slot) if enabled(self.control, index) && found(slot, address) => Some(1_u8.wrapping_shl(index)),
            Ok(_) | Err(_) => None,
        });
        Hits(bits.fold(0, |all, bit| all | bit))
    }

    /// 番地 `at` の命令を始める前に当たるスロット。
    ///
    /// # 契約
    /// - 後: 実行のスロットで番地が `at` のもの @test(sake-linux-core ptrace::hardware::tests::execution_hits_only_the_exact_address)
    #[must_use]
    pub fn executes(&self, at: u64) -> Hits {
        self.matching(|slot, address| slot.watches == Watches::Execute && address == at)
    }

    /// `touch` の向きで `span` に触れると当たるスロット。
    ///
    /// # 契約
    /// - 後: 書き込みのスロットは書き込みに、読み書きのスロットは両方に、範囲が重なれば当たる @test(sake-linux-core ptrace::hardware::tests::accesses_hit_the_slots_that_overlap)
    #[must_use]
    pub fn touched(&self, touch: Touch, span: Span) -> Hits {
        self.matching(|slot, address| {
            let wanted = match slot.watches {
                Watches::Execute => false,
                Watches::Writes => touch == Touch::Write,
                Watches::Accesses => true,
            };
            wanted && span.length != 0 && address < span.at.saturating_add(span.length) && span.at < address.saturating_add(slot.length)
        })
    }

    /// 例外 #DB で DR6 を置き直す。`stepped` は一命令ごとの実行の例外でもあるか。
    ///
    /// # 契約
    /// - 後: DR6 は予約のビットと当たったスロット、一命令ごとなら BS @test(sake-linux-core ptrace::hardware::tests::a_trap_replaces_the_status)
    pub fn trapped(&mut self, hits: Hits, stepped: Stepped) {
        let single = match stepped {
            Stepped::Single => SINGLE_STEP,
            Stepped::Not => 0,
        };
        self.status = STATUS_RESERVED | u64::from(hits.0) | single;
    }
}

/// 例外が一命令ごとの実行のものか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stepped {
    /// 一命令ごとの実行。
    Single,
    /// そうでない。
    Not,
}

#[cfg(test)]
mod tests;
