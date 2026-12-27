//! シェーダーを並びで実行する機械。

use super::*;

/// 開いた条件か繰り返しの、終わったら戻す並び。
#[derive(Clone, Copy, Debug)]
pub(super) enum Frame {
    /// 条件: 入る前に続いていた並びと、替わりに続ける並び。
    If(Lane, Lane),
    /// 繰り返し: 入る前に続いていた並びと、回った数と、次の回を待つ並び。
    Loop(Lane, usize, Lane),
}

/// 一つのシェーダーの、レジスタの全て。
#[derive(Debug)]
pub(in crate::shading) struct Machine<'a> {
    /// シェーダー。
    pub(super) code: &'a Recipe,
    /// 定数のバッファの口ごとの、四つの要素の並び。
    pub(super) constants: &'a [Vec<[u32; PARTS]>],
    /// 一時のレジスタ。
    pub(super) temps: Vec<Register>,
    /// 番号で引く並び。
    pub(super) arrays: Vec<Vec<Register>>,
    /// 入力。
    pub(in crate::shading) inputs: Vec<Register>,
    /// 出力。
    pub(in crate::shading) outputs: Vec<Register>,
    /// 書いた深さ。
    pub(in crate::shading) depth: Lane,
    /// 捨てていない並び。
    pub(in crate::shading) kept: Lane,
    /// 動かす並び。
    pub(in crate::shading) active: Lane,
    /// 計算の段の読み書きするバッファ。
    pub(in crate::shading) bank: Bank,
    /// 続いている並び。
    pub(super) live: Lane,
    /// 開いた条件と繰り返し。
    pub(super) frames: Vec<Frame>,
    /// 次に進める命令の番号。
    pub(super) next: usize,
}

impl<'a> Machine<'a> {
    /// シェーダー `code` を定数 `constants` で進める所。
    ///
    /// # 契約
    /// - 後: レジスタは全て 0 @test(a_shader_runs_every_lane)
    pub(in crate::shading) fn new(code: &'a Recipe, constants: &'a [Vec<[u32; PARTS]>]) -> Self {
        let zero = [NONE; PARTS];
        Machine {
            code, constants, temps: vec![zero; code.temps], arrays: code.arrays.iter().map(|len| vec![zero; *len]).collect(),
            inputs: vec![zero; code.inputs], outputs: vec![zero; code.outputs], depth: NONE, kept: ALL, active: ALL, bank: Bank::default(),
            live: ALL, frames: Vec::new(), next: 0,
        }
    }

    /// 置き場所 `place` の、番号に `more` を足した所の要素 `part`。足し算は 32 ビットで折り返す (負の足し分は前の番号を指す)。
    ///
    /// # 契約
    /// - 後: 並びの外は 0 @test(a_shader_runs_every_lane)
    pub(super) fn stored(&self, place: Place, more: u32, part: usize) -> Lane {
        let from = |file: &[Register], at: usize| file.get(moved_to(at, more)).and_then(|register| register.get(part)).copied().absent(Absent::PastEnd, NONE);
        let word = |file: &[[u32; PARTS]], at: usize| [file.get(moved_to(at, more)).and_then(|register| register.get(part)).copied().absent(Absent::PastEnd, 0); LANES];
        match place {
            Place::Temp(at) => from(&self.temps, at),
            Place::Input(at) => from(&self.inputs, at),
            Place::Output(at) => from(&self.outputs, at),
            Place::Array(array, at) => self.arrays.get(array).map(|file| from(file, at)).absent(Absent::PastEnd, NONE),
            Place::Constant(slot, at) => self.constants.get(slot).map(|file| word(file, at)).absent(Absent::PastEnd, NONE),
            Place::Table(at) => word(&self.code.table, at),
            Place::Depth => self.depth,
        }
    }

    /// 番号に足す値の並び。
    ///
    /// # 契約
    /// - 後: レジスタの要素の値 @test(a_shader_runs_every_lane)
    pub(super) fn shift(&self, moved: Moved) -> Lane {
        self.stored(Place::Temp(moved.temp), 0, moved.part)
    }

    /// 読む引数 `read` の要素 `part`。
    ///
    /// # 契約
    /// - 後: 並べ替え・番号のずれ・絶対値・符号の順に求めた値 @test(a_shader_runs_every_lane)
    pub(super) fn read(&self, read: &Read, part: usize) -> Lane {
        let value = match &read.value {
            Value::Literal(parts) => [parts.get(part).copied().absent(Absent::PastEnd, 0); LANES],
            Value::Register { place, moved, parts } => {
                let part = parts.get(part).copied().absent(Absent::PastEnd, 0);
                match moved.map(|moved| self.shift(moved)) {
                    None => self.stored(*place, 0, part),
                    Some(shift) => {
                        let mut made = NONE;
                        let mut last = None;
                        for (at, (made, more)) in made.iter_mut().zip(&shift).enumerate() {
                            // 隣の並びは同じ番号のことが多いので、同じ所は一度だけ引く。
                            let found = match last {
                                Some((known, found)) if known == *more => found,
                                _ => self.stored(*place, *more, part),
                            };
                            last = Some((*more, found));
                            *made = found.get(at).copied().absent(Absent::PastEnd, 0);
                        }
                        made
                    }
                }
            }
        };
        // 印の無い値は、正規の数より小さくてもそのまま写る。
        match (read.absolute, read.negative) {
            (false, false) => value,
            (false, true) => each(&value, |word| math::real(word).to_bits() ^ 0x8000_0000),
            (true, false) => each(&value, |word| math::real(word).to_bits() & 0x7FFF_FFFF),
            (true, true) => each(&value, |word| math::real(word).to_bits() | 0x8000_0000),
        }
    }

    /// 読む引数 `read` の四つの要素。
    ///
    /// # 契約
    /// - 後: 要素ごとの [`Machine::read`]
    pub(super) fn register(&self, read: &Read) -> Register {
        [self.read(read, 0), self.read(read, 1), self.read(read, 2), self.read(read, 3)]
    }

    /// 書く引数 `to` へ、続いている並び `live` だけ `value` を書く。
    ///
    /// # 契約
    /// - 後: 覆いの要素の、続いている並びだけが変わる。並びの外は書かない @test(a_shader_runs_every_lane)
    pub(super) fn write(&mut self, to: &Write, value: &Register, live: &Lane) {
        let Some(place) = to.place else { return };
        let shift = to.moved.map(|moved| self.shift(moved));
        for (part, (value, wanted)) in value.iter().zip(to.mask).enumerate() {
            if !wanted {
                continue;
            }
            let value = if to.saturate { each(value, |word| math::unit(math::real(word)).to_bits()) } else { *value };
            let put = |machine: &mut Self, more: u32, live: &Lane| {
                let register = match place {
                    Place::Temp(at) => machine.temps.get_mut(moved_to(at, more)),
                    Place::Output(at) => machine.outputs.get_mut(moved_to(at, more)),
                    Place::Array(array, at) => machine.arrays.get_mut(array).and_then(|file| file.get_mut(moved_to(at, more))),
                    Place::Depth => {
                        machine.depth = select(live, &value, &machine.depth);
                        None
                    }
                    Place::Input(_) | Place::Constant(..) | Place::Table(_) => None,
                };
                if let Some(old) = register.and_then(|register| register.get_mut(part)) {
                    *old = if *live == ALL { value } else { select(live, &value, old) };
                }
            };
            match shift {
                None => put(self, 0, live),
                Some(shift) => {
                    for (at, (more, live)) in shift.iter().zip(live).enumerate() {
                        let mut one = NONE;
                        if let Some(one) = one.get_mut(at) {
                            *one = *live;
                        }
                        put(self, *more, &one);
                    }
                }
            }
        }
    }

    /// 要素ごとに `act` で求めた値を `to` へ書く。
    ///
    /// # 契約
    /// - 後: 覆いの要素の値を全て求めてから書く (書く先を読む命令も、前の値を読む) @test(a_shader_runs_every_lane)
    pub(super) fn parts<F: Fn(&Self, usize) -> Lane>(&mut self, to: &Write, live: &Lane, act: F) {
        let mut made = [NONE; PARTS];
        for (part, (made, wanted)) in made.iter_mut().zip(to.mask).enumerate() {
            if wanted {
                *made = act(self, part);
            }
        }
        self.write(to, &made, live);
    }

    /// 整数として読む引数 `read` の要素 `part`。符号の印は 2 の補数。
    ///
    /// # 契約
    /// - 後: 整数の並び @test(a_shader_runs_every_lane)
    pub(super) fn integer(&self, read: &Read, part: usize) -> Lane {
        let value = self.read(&Read { negative: false, ..*read }, part);
        if read.negative { unary(Unary::Negate, &value) } else { value }
    }

    /// 二つの書く先の命令。両方の値を求めてから書く。
    ///
    /// # 契約
    /// - 後: `act` の二つの値を、二つの書く先の覆いの要素に書いた @test(a_shader_runs_every_lane)
    pub(super) fn both<F: Fn(&Self, usize) -> [Lane; 2]>(&mut self, to: [&Write; 2], live: &Lane, act: F) {
        let mut made = [[NONE; PARTS]; 2];
        let [first, second] = &mut made;
        for (part, (first, second)) in first.iter_mut().zip(second).enumerate() {
            [*first, *second] = act(self, part);
        }
        for (to, made) in to.into_iter().zip(&made) {
            self.write(to, made, live);
        }
    }

    /// 条件 `test` の、真偽が `wanted` の並び。
    ///
    /// # 契約
    /// - 後: 0 でないことが `wanted` に等しい並びは全てのビットが 1 @test(a_shader_runs_every_lane)
    pub(super) fn passes(&self, wanted: bool, test: &Read) -> Lane {
        each(&self.read(test, 0), |word| truth((word != 0) == wanted))
    }
}
