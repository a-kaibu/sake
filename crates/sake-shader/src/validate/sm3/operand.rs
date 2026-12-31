//! vs_3_0 の元と書く先の語。

use super::flow::COUNTER;
use super::*;

/// 元の語。
#[derive(Clone, Copy, Debug)]
pub(super) struct Operand {
    /// レジスタ。
    pub register: Register,
    /// 成分の入れ替え。
    pub swizzle: u32,
    /// 相対の番地か。
    pub relative: bool,
    /// 相対の番地が aL か。
    pub counted: bool,
}

impl Operand {
    /// 一つの成分を四つに並べたか。
    ///
    /// # 契約
    /// - 後: 入れ替えが .xxxx・.yyyy・.zzzz・.wwww なら真 @test(sake::guests d3d9sm3::the_default_host_matches_windows)
    pub(super) const fn replicated(&self) -> bool {
        matches!(self.swizzle, 0x00 | 0x55 | 0xAA | 0xFF)
    }

    /// 位置 `places` の入れ替えが指す成分の集まり。
    ///
    /// # 契約
    /// - 後: 下の 4 ビットの集まり @test(sake::guests d3d9sm3::the_default_host_matches_windows)
    pub(super) const fn components(&self, places: u32) -> u32 {
        let mut found = 0;
        if places & 1 != 0 {
            found |= 1 << (self.swizzle % 4);
        }
        if places & 2 != 0 {
            found |= 1 << ((self.swizzle >> 2) % 4);
        }
        if places & 4 != 0 {
            found |= 1 << ((self.swizzle >> 4) % 4);
        }
        if places & 8 != 0 {
            found |= 1 << ((self.swizzle >> 6) % 4);
        }
        found
    }
}

/// a0 の一つの成分を指す番地の語か。
const fn address(word: u32) -> bool {
    matches!(word, 0xB000_0000 | 0xB055_0000 | 0xB0AA_0000 | 0xB0FF_0000)
}

/// 元の語を `count` 個読む。相対の番地の元の後には a0 の一つの成分か aL の語が要る。
///
/// # 契約
/// - 拒む: 語が足りないか余るか、そのまま・符号の逆転・絶対値・符号を逆にした絶対値の外の修飾か、定数でない元の a0 の相対の番地か、定数と入力でない元の aL の相対の番地なら `None`
/// - 後: `count` 個の元 @test(sake::guests d3d9sm3::the_default_host_matches_windows)
pub(super) fn sources(mut rest: &[u32], count: usize) -> Option<Vec<Operand>> {
    let mut found = Vec::with_capacity(count);
    for _ in 0..count {
        let (&word, left) = rest.split_first()?;
        rest = left;
        if word & 0x8000_C000 != 0x8000_0000 || !matches!(word >> 24 & 0xF, 0 | 1 | 11 | 12) {
            return None;
        }
        let mut operand = Operand { register: Register::from_word(word)?, swizzle: word >> 16 & 0xFF, relative: word & 0x2000 != 0, counted: false };
        if operand.relative {
            let (&by, left) = rest.split_first()?;
            rest = left;
            operand.counted = by == COUNTER;
            let indexed = if operand.counted { matches!(operand.register.file, File::Constant | File::Input) } else { operand.register.file == File::Constant && address(by) };
            if !indexed {
                return None;
            }
        }
        found.push(operand);
    }
    rest.is_empty().then_some(found)
}

/// 一つの命令が読む定数と入力の数の決まり。
///
/// # 契約
/// - 拒む: 定数と入力の両方が二つ以上なら `None`
/// - 後: 二つ以上の違う定数か入力を読めばその誤り @test(sake::guests d3d9sm3::the_default_host_matches_windows)
pub(super) fn ports(stage: Stage, sources: &[Operand]) -> Option<Vec<Fault>> {
    let distinct = |file: File| {
        let mut seen: Vec<(u32, bool)> = Vec::new();
        for source in sources {
            let named = (source.register.index, source.relative);
            if source.register.file == file && !seen.contains(&named) {
                seen.push(named);
            }
        }
        seen
    };
    let (constants, inputs) = (distinct(File::Constant), distinct(File::Input));
    let mixed = constants.len() > 1 && constants.iter().any(|&(_, relative)| relative);
    let (constants, inputs) = (constants.len(), inputs.len());
    match (constants > 1, inputs > 1) {
        (false, false) => Some(Vec::new()),
        (true, false) => {
            let count = Fault::new(stage.pick(0x2F0, 0x248), format!("{constants} different constant registers (c#) read by instruction.  Max. different constant registers readable per instruction is 1.{}", stage.pick(" ", "")));
            if mixed {
                let together = Fault::new(0x2ED, "Absolute and relative addressing of constant registers cannot be combined in one instruction.".to_owned());
                return Some(vec![together, count]);
            }
            Some(vec![count])
        }
        (false, true) => Some(vec![Fault::new(stage.pick(0x2EF, 0x247), format!("{inputs} different input registers ({}) read by instruction.  Max. different input registers readable per instruction is 1.{}", stage.pick("v#", "v*#"), stage.pick(" ", "")))]),
        (true, true) => None,
    }
}
