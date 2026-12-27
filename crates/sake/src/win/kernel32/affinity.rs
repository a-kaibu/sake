//! プロセスとスレッドの CPU の割り当て (kernel32 の `OpenProcess`・`GetProcessAffinityMask`・`SetProcessAffinityMask`・
//! `SetThreadAffinityMask`・`SetThreadIdealProcessor`)。
//!
//! 吉里吉里2 は起動の初めに自分のプロセスを PROCESS_QUERY_INFORMATION で開いて割り当てを問い、止めて作った
//! スレッドを最初の CPU に固めてから動かす。sake が見せる CPU は、Windows 実機 (CI の windows-2025) と同じ 4 つ
//! (guest/affinity.golden の `ask.pseudo`)。スレッドの進め方は割り当てで変わらないので、マスクと望みの CPU
//! ([`Placement`]) は覚えて返すだけ。
//! 開けるプロセスは自分だけ。

use sake_kernel32_core::counts::Bit;
use sake_kernel32_core::counts::Common;
use sake_save::Save;

/// プロセスとシステムの CPU のマスク (Windows 実機の 4 つの CPU。guest/affinity.golden の `ask.pseudo` の process と system)。
pub const PROCESSORS: u32 = 0xF;

/// 望みの CPU の番号として受け入れる最大 (MAXIMUM_PROCESSORS。変えずに問うだけの番号)。
pub const MAXIMUM_PROCESSORS: u32 = 64;

/// 走らせてよい CPU の、0 でないマスク ([`Mask::of`] と [`Mask::shared`] だけが作る)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent, valid = |mask: &Mask| Mask::of(mask.value()).is_some())]
pub struct Mask(u8);

impl Mask {
    /// 見せる CPU の全て。
    const ALL: Mask = Mask(0xF);

    /// ゲストの値 `value` のマスク。
    ///
    /// # 契約
    /// - 拒む: 0 か [`PROCESSORS`] の外のビットを含めば `None`
    /// - 後: `value` のビットのマスク @kani(affinity_placement)
    #[must_use]
    pub const fn of(value: u32) -> Option<Mask> {
        if value == 0 || value & !PROCESSORS != 0 {
            return None;
        }
        let [narrowed, _, _, _] = value.to_le_bytes();
        Some(Mask(narrowed))
    }

    /// `value` のビットのうち、見せる CPU のもの。
    ///
    /// # 契約
    /// - 拒む: 見せる CPU のビットが一つも無ければ `None`
    /// - 後: `value` と [`PROCESSORS`] の両方に立つビットのマスク @test(sake::guests affinity::the_default_host_matches_windows)
    #[must_use]
    pub const fn existing(value: u64) -> Option<Mask> {
        let [low, ..] = value.to_le_bytes();
        Mask(low).shared(Mask::ALL)
    }

    /// `other` と共に持つ CPU のマスク。
    ///
    /// # 契約
    /// - 拒む: 共に持つ CPU が無ければ `None`
    /// - 後: 両方に立つビットだけのマスク @kani(affinity_placement)
    #[must_use]
    pub const fn shared(self, other: Mask) -> Option<Mask> {
        match (Common { one: self.0, other: other.0 }).mask() {
            0 => None,
            both => Some(Mask(both)),
        }
    }

    /// ゲストに見せる値。
    ///
    /// # 契約
    /// - 後: マスクのビットの値 @kani(affinity_placement)
    #[must_use]
    pub const fn value(self) -> u32 {
        u32::from_le_bytes([self.0, 0, 0, 0])
    }
}

const _: () = assert!(Mask::ALL.value() == PROCESSORS);

/// スレッドを走らせる CPU: 割り当てのマスクと、その中の望みの CPU。
///
/// 望みの CPU はいつもマスクの中にある。欄は private で、[`Placement::confine`] と [`Placement::prefer`] だけが変える。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Placement {
    /// 走らせてよい CPU。
    #[save(1)]
    mask: Mask,
    /// 望みの CPU の番号。
    #[save(2)]
    ideal: u8,
}

impl Placement {
    /// 作ったばかりのスレッド: どの CPU でもよく、望みは最初の CPU (Windows は順に割り当て、実行ごとに変わる)。
    pub(in crate::win) const START: Placement = Placement { mask: Mask::ALL, ideal: 0 };

    /// マスクを `mask` にして、前のマスクを返す。
    ///
    /// # 契約
    /// - 後: 前のマスクを返して `mask` を覚える。望みの CPU は、マスクの中にあれば変えず、外れれば [`Placement::nearest`] に移す (guest/idealmove.golden) @kani(affinity_placement)
    pub const fn confine(&mut self, mask: Mask) -> Mask {
        let previous = self.mask;
        self.mask = mask;
        self.ideal = self.nearest();
        previous
    }

    /// 走らせてよい CPU。
    ///
    /// # 契約
    /// - 後: 最後に [`Placement::confine`] で置いたマスク @kani(affinity_placement)
    #[must_use]
    pub const fn mask(self) -> Mask {
        self.mask
    }

    /// 望みの CPU を `processor` にして、前の望みの CPU を返す。
    ///
    /// # 契約
    /// - 拒む: [`MAXIMUM_PROCESSORS`] を超える番号は `None` (何も変えない)
    /// - 後: 前の望みの CPU を返す。`processor` がマスクの中の CPU ならそれを望みの CPU にし、他は変えない (guest/idealproc.golden) @kani(affinity_placement)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<u32>)]
    pub const fn prefer(&mut self, processor: u32) -> Option<u32> {
        if processor > MAXIMUM_PROCESSORS {
            return None;
        }
        let previous = self.ideal;
        let [asked, _, _, _] = processor.to_le_bytes();
        if self.allows(asked) {
            self.ideal = asked;
        }
        Some(u32::from_le_bytes([previous, 0, 0, 0]))
    }

    /// マスクの中で望みの CPU に最も近い CPU。
    ///
    /// # 契約
    /// - 後: 望みの CPU がマスクの中にあればそれ、外れれば、0 は 2・1・3、1 は 3・0・2、2 は 1・3・0、3 は 0・2・1 の順で初めにマスクに入る CPU (guest/idealmove.golden) @kani(affinity_placement)
    const fn nearest(self) -> u8 {
        let [first, second, third] = match self.ideal {
            0 => [2, 1, 3],
            1 => [3, 0, 2],
            2 => [1, 3, 0],
            _ => [0, 2, 1],
        };
        if self.allows(self.ideal) {
            self.ideal
        } else if self.allows(first) {
            first
        } else if self.allows(second) {
            second
        } else {
            third
        }
    }

    /// マスクが `processor` を含むか。
    ///
    /// # 契約
    /// - 後: `processor` 番目のビットがマスクに立っていれば真 (マスクの幅の外の番号は偽) @kani(affinity_placement)
    const fn allows(self, processor: u8) -> bool {
        Bit { mask: self.mask.0, index: processor }.is_set()
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::PROCESSORS;

    /// 見せる CPU のマスクは、Windows 実機で問うたマスクと同じ。
    #[test]
    fn processors_are_the_measured_mask() {
        let golden = include_str!("../../../../../guest/affinity.golden");
        let line = golden.lines().find(|line| line.starts_with("ask.pseudo=")).unwrap_or_default();
        let expected = format!("process={PROCESSORS:#010x} system={PROCESSORS:#010x}");
        assert!(line.contains(&expected), "{line}");
    }
}
