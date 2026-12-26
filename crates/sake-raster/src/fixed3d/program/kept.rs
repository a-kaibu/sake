//! 段の標本のうち、重みの和を 1/128 の刻みで持つ成分 (D3D8.TEX.SUMS)。
//!
//! 写し (mov) だけを経て画素になる成分は切り捨て、他の演算か次の読み取りに読まれる成分は刻みで持つ。
//! 命令の列を後ろから辿り、レジスターの成分ごとに「後で読まれるか」と「演算に読まれるか」を持つ。

use super::{Fetch, Issue, Lookup, Operand, Operation, PixelProgram, Register, SAMPLERS, Step, TEMPS, TexOrigin};

/// 成分の集まり (下の桁から赤、緑、青、アルファ)。
const EVERY: u8 = 0xF;
const COLOR: u8 = 0x7;

/// レジスターの成分ごとの、この後の使われ方。
#[derive(Clone, Copy, Debug, Default)]
struct Use {
    read: u8,
    computed: u8,
}

/// r# と t# の使われ方。
#[derive(Default)]
struct Uses {
    temps: [Use; TEMPS],
    textures: [Use; SAMPLERS],
}

impl Uses {
    fn of(&mut self, register: Register) -> Option<&mut Use> {
        register.slot(&mut self.temps, &mut self.textures)
    }

    /// `register` に書く成分 `mask` の使われ方を取り出す。書く前の値はこの先で使われない。
    fn taken(&mut self, register: Register, mask: u8) -> Use {
        let Some(held) = self.of(register) else { return Use::default() };
        let taken = Use { read: held.read & mask, computed: held.computed & mask };
        *held = Use { read: held.read & !mask, computed: held.computed & !mask };
        taken
    }

    fn add(&mut self, register: Register, read: u8, computed: u8) {
        if let Some(held) = self.of(register) {
            held.read |= read;
            held.computed |= computed;
        }
    }

    /// 引数 `operand` の、答えの成分 `lanes` の元を読む。`computed` の成分は演算が読む。
    fn source(&mut self, operand: Operand, lanes: u8, computed: u8) {
        let from = |wanted: u8| match operand.replicate {
            Some(lane) if wanted != 0 => 1 << (lane & 3),
            Some(_) => 0,
            None => wanted,
        };
        self.add(operand.register, from(lanes), from(computed));
    }

    /// 演算が `operand` の成分 `lanes` を読む。
    fn computed(&mut self, operand: Operand, lanes: u8) {
        self.source(operand, lanes, lanes);
    }

    /// 命令 `step` の答えの使われ方 `used` を、引数に移す。
    fn step(&mut self, step: Step, used: Use) {
        if used.read == 0 {
            return;
        }
        match step.operation {
            Operation::Move(a) => self.source(a, used.read, used.computed),
            Operation::Add(a, b) | Operation::Subtract(a, b) | Operation::Multiply(a, b) => {
                for operand in [a, b] {
                    self.computed(operand, used.read);
                }
            }
            Operation::MultiplyAdd(a, b, c) | Operation::Interpolate(a, b, c) | Operation::Above(a, b, c) | Operation::Positive(a, b, c) => {
                for operand in [a, b, c] {
                    self.computed(operand, used.read);
                }
            }
            Operation::Dot3(a, b) => {
                for operand in [a, b] {
                    self.computed(operand, COLOR);
                }
            }
            Operation::Dot4(a, b) => {
                for operand in [a, b] {
                    self.computed(operand, EVERY);
                }
            }
            Operation::Bump(a, b) => {
                self.computed(a, used.read);
                self.computed(b, 0x3);
            }
        }
    }

    /// 同じ枠の命令を後ろから辿る。どちらも書く前の値を読む。
    fn issue(&mut self, issue: Issue) {
        let first = self.taken(issue.first.to, issue.first.mask);
        let second = issue.second.map(|step| (step, self.taken(step.to, step.mask)));
        self.step(issue.first, first);
        if let Some((step, used)) = second {
            self.step(step, used);
        }
    }

    /// テクスチャの命令を後ろから辿り、標本を読んだ段と、刻みで持つ成分を返す。
    fn fetch(&mut self, fetch: Fetch) -> Option<(usize, u8)> {
        match fetch {
            Fetch::Sample { to, stage } | Fetch::Load { to, stage, source: _ } => {
                let used = self.taken(to, EVERY);
                if let Fetch::Load { source, .. } = fetch
                    && let TexOrigin::Temp(index) = source.from
                {
                    self.add(Register::Temp(index), COLOR, COLOR);
                }
                Some((stage, used.computed))
            }
            Fetch::Dependent { to, stage, source, lookup } => {
                let used = self.taken(to, EVERY);
                self.computed(source, EVERY);
                // texbeml の明るさは読んだ値に掛ける。
                let computed = if lookup == (Lookup::Bump { lit: true }) { EVERY } else { used.computed };
                Some((stage, computed))
            }
            Fetch::Coordinate { to, stage: _ } => {
                self.taken(to, EVERY);
                None
            }
            Fetch::Copy { to, source } => {
                self.taken(to, EVERY);
                if let TexOrigin::Temp(index) = source.from {
                    self.add(Register::Temp(index), COLOR, COLOR);
                }
                None
            }
            Fetch::KillTemp(index) => {
                self.add(Register::Temp(index), COLOR, 0);
                None
            }
            Fetch::DepthRows { source, stage: _ } => {
                self.computed(source, COLOR);
                None
            }
            Fetch::DepthRatio(index) => {
                self.add(Register::Temp(index), COLOR, COLOR);
                None
            }
            Fetch::Kill { stage: _ } => None,
        }
    }
}

impl PixelProgram {
    /// phase の前と後の段ごとの、番号の段の標本のうち 1/128 の刻みで持つ成分。
    ///
    /// # 契約
    /// - 後: 画素になるまで mov だけを経る成分は 0 @test(sake::guests d3d8pssum::the_default_host_matches_windows) @test(sake::guests d3d8ps14::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::fixed3d) fn kept(&self) -> [[u8; SAMPLERS]; 2] {
        let mut uses = Uses::default();
        uses.add(Register::Temp(0), EVERY, 0);
        let mut kept = [[0; SAMPLERS]; 2];
        let [first, later] = &mut kept;
        let phases = [(&self.later.fetches, &self.later.steps, later), (&self.fetches, &self.steps, first)];
        for (fetches, steps, stages) in phases {
            for issue in steps.iter().rev() {
                uses.issue(*issue);
            }
            for fetch in fetches.iter().rev() {
                if let Some((stage, lanes)) = uses.fetch(*fetch)
                    && let Some(slot) = stages.get_mut(stage)
                {
                    *slot = lanes;
                }
            }
        }
        kept
    }
}
