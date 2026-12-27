//! ピクセルシェーダー ps_1_1 の決まり。
//!
//! 合うと言うのは DirectX 9 SDK の ps_1_1 の決まりを全て満たす列だけ (Windows 実機 guest/d3d9shade.golden で三つを作った)。
//! 誤りは guest/d3d9rule.golden で測ったもの。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::registers::{plural, starred};
use super::{DEF, Fault, Step};

/// テクスチャを標本する tex。
pub const TEX: u32 = 0x42;
/// 青・緑・赤の成分。
const COLORS: u32 = 7;
/// 四つの成分全て。
const WHOLE: u32 = 15;
/// 誤りの文の成分の名前。
const NAMES: [&str; 4] = ["r/0", "g/1", "b/2", "a/3"];

/// 語 `word` の下の 8 ビットの番号。他のビットが `rest` でなければ `None`。
///
/// # 契約
/// - 拒む: 番号の外のビットが `rest` と違うか、番号が `count` 以上なら `None`
/// - 後: `count` より小さい番号 @kani(d3d9_shader_registers)
#[flux_rs::spec(fn(u32, u32, count: u32) -> Option<u32{v: v < count}>)]
const fn numbered(word: u32, rest: u32, count: u32) -> Option<u32> {
    let number = word & 0xFF;
    if word & !0xFF == rest && number < count { Some(number) } else { None }
}

/// 読む元の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    /// 読める。
    Fine,
    /// 標本していないテクスチャ t の番号。
    Unsampled(u32),
    /// 規則を測っていない。
    Unmeasured,
}

/// 検査している ps_1_1 のシェーダー。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Pixel11 {
    /// r0 と r1 の書いた成分 (r0 が下の 4 ビット)。
    #[save(1)]
    pub temps: u32,
    /// 標本した t0 から t3 の集まり。
    #[save(2)]
    pub sampled: u32,
    /// 使った算術の命令の数。
    #[save(3)]
    pub arithmetic: u32,
    /// def の決めた定数の集まり。
    #[save(4)]
    pub constants: u32,
    /// 誤った tex を、標本したことにするか測っていないか。
    #[save(5)]
    pub doubtful: bool,
}

/// 命令の読む成分の印。
#[derive(Clone, Copy, Debug)]
pub struct Needed(pub u32);

impl Pixel11 {
    /// 元の語 `word` を、命令の読む成分 `needed` で読めるか。
    ///
    /// # 契約
    /// - 後: 並べ替えも修飾も無い (またはアルファだけを並べた) r・v・c・t で、番号が範囲の中、r は読む成分を全て書いてあり、t は標本してあれば読める。全ての成分で読む標本していない t はその誤り @kani(d3d9_shader_registers) @test(only_sound_shaders_are_taken)
    ///
    /// 篩型で絞らない: 語はどの値でも (分けるだけ)
    pub fn reads(self, word: u32, needed: Needed) -> Read {
        let (base, mask) = match word & 0x00FF_0000 {
            0x00E4_0000 => (word & !0x00FF_0000, needed.0),
            0x00FF_0000 => (word & !0x00FF_0000, 8),
            _ => return Read::Unmeasured,
        };
        if let Some(number) = numbered(base, 0xB000_0000, 4) {
            return match self.sampled >> number & 1 {
                1 => Read::Fine,
                _ if mask == WHOLE && !self.doubtful => Read::Unsampled(number),
                _ => Read::Unmeasured,
            };
        }
        let temp = numbered(base, 0x8000_0000, 2).is_some_and(|number| mask & !(self.temps >> number.saturating_mul(4)) == 0);
        if temp || numbered(base, 0x9000_0000, 2).is_some() || numbered(base, 0xA000_0000, 8).is_some() { Read::Fine } else { Read::Unmeasured }
    }

    /// 算術の命令が書く先 `word` に書くことを覚え、書く成分を返す。
    ///
    /// # 契約
    /// - 拒む: 修飾の無い r0 か r1 の、色・アルファ・全てのどれかの成分でないか、九つ目の算術の命令なら `None`
    /// - 後: 書く成分 @test(only_sound_shaders_are_taken)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 語はどの値でも (分けるだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<u32>)]
    fn writes(&mut self, word: u32) -> Option<u32> {
        let mask = word >> 16 & WHOLE;
        let number = numbered(word & !0x000F_0000, 0x8000_0000, 2)?;
        if !matches!(mask, COLORS | 8 | WHOLE) || self.arithmetic >= 8 {
            return None;
        }
        self.temps |= mask << number.saturating_mul(4);
        self.arithmetic = self.arithmetic.saturating_add(1);
        Some(mask)
    }

    /// 命令 `opcode` を検査して覚える。
    ///
    /// # 契約
    /// - 後: [`super::Program::instruction`] の答え @test(only_sound_shaders_are_taken) @test(sake::guests d3d9rule::the_default_host_matches_windows) @test(sake::guests d3d9shade::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32]) -> Step)]
    pub(super) fn instruction(&mut self, opcode: u32, operands: &[u32]) -> Step {
        match (opcode, operands) {
            (DEF, [target, ..]) => {
                let fresh = self.temps | self.sampled | self.arithmetic == 0 && !self.doubtful;
                let number = numbered(*target, 0xA00F_0000, 8).filter(|number| fresh && self.constants >> number & 1 == 0);
                self.constants |= number.map(|number| 1 << number).absent(Absent::Omitted, 0);
                Step::fits(number.is_some())
            }
            (TEX, [target]) => self.sample(*target),
            _ => self.compute(opcode, operands).absent(Absent::Declined, Step::Unmeasured),
        }
    }

    /// 標本の命令 tex。
    ///
    /// # 契約
    /// - 後: 算術の後か、無い段ならその誤り。標本は小さい番号から順に置く @test(sake::guests d3d9rule::the_default_host_matches_windows) @test(only_sound_shaders_are_taken)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Step)]
    fn sample(&mut self, target: u32) -> Step {
        let Some(number) = numbered(target, 0xB00F_0000, 0x100) else {
            return Step::Unmeasured;
        };
        let fault = match (self.arithmetic > 0, number > 3) {
            (true, true) => return Step::Unmeasured,
            (true, false) => Fault::new(0x37, "Cannot use tex* instruction after non-tex* instruction.".to_owned()),
            (false, true) => Fault::new(0x26, format!("Invalid dest reg num: {number}. Max allowed for this reg type is 3.")),
            (false, false) => {
                let fresh = self.sampled >> number == 0;
                self.sampled |= 1 << number;
                return Step::fits(fresh);
            }
        };
        self.doubtful = true;
        Step::fault(fault)
    }

    /// 算術の命令。
    ///
    /// # 契約
    /// - 拒む: 規則を持たない命令か書き方なら `None`
    /// - 後: 書いた成分を覚え、標本していない t を読めばその誤り @test(only_sound_shaders_are_taken) @test(sake::guests d3d9rule::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 書いた成分を覚えた後で拒む (呼び出し元は止まる)
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32]) -> Option<Step>)]
    fn compute(&mut self, opcode: u32, operands: &[u32]) -> Option<Step> {
        let (&target, sources) = operands.split_first()?;
        let before = *self;
        let mask = self.writes(target)?;
        let read = match (opcode, sources) {
            (0x01, [_]) | (0x02 | 0x03 | 0x05, [_, _]) => mask,
            // 内積は色の三つを読み、アルファだけには書けない。
            (0x08, [_, _]) if mask & COLORS == COLORS => COLORS,
            _ => return None,
        };
        let mut faults = Vec::new();
        for source in sources {
            match before.reads(*source, Needed(read)) {
                Read::Fine => {}
                Read::Unsampled(number) if faults.is_empty() => faults.push(Fault::new(0x24, format!("Read of uninitialized components(*) in t{number}: {}", starred(NAMES, WHOLE)))),
                Read::Unsampled(_) | Read::Unmeasured => return None,
            }
        }
        Some(Step::Go(faults))
    }

    /// 終わりの決まり。
    ///
    /// # 契約
    /// - 後: 答えの r0 の四つの成分を書いていなければその誤り @test(only_sound_shaders_are_taken) @test(sake::guests d3d9rule::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない (覚えたことを見るだけ)
    pub(super) fn finish(&self) -> Step {
        let missing = WHOLE & !self.temps;
        if missing == 0 {
            return Step::fits(true);
        }
        Step::fault(Fault::shader(0x5A, format!("r0 must be written by shader. Uninitialized component{}(*): {}", plural(missing), starred(NAMES, missing))))
    }
}
