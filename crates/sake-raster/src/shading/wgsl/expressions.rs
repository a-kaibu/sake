//! 命令の引数の読み書きの式を書く。

use super::*;

impl Writer<'_> {
    /// 置き場所 `place` の、番号に `shift` を足した所の要素 `part` を読む式。
    ///
    /// # 契約
    /// - 後: 並びの外は 0 @test(every_step_becomes_valid_wgsl)
    pub(super) fn stored(&self, place: Place, shift: Option<&str>, part: usize) -> String {
        let none = || String::from("vec4<u32>()");
        let register = |file: File, at: usize| {
            let (name, len) = self.file(file);
            if len == 0 {
                return none();
            }
            let Some(shift) = shift else {
                return if at < len { format!("{name}[{at}][{part}]") } else { none() };
            };
            format!("load_{name}({}u, {shift}, {part}u)", word(at))
        };
        match place {
            Place::Temp(at) => register(File::Temp, at),
            Place::Input(at) => register(File::Input, at),
            Place::Output(at) => register(File::Output, at),
            Place::Array(array, at) => register(File::Array(array), at),
            Place::Constant(slot, at) => match u32::try_from(slot).ok().filter(|slot| self.slots().contains(slot)) {
                Some(slot) => format!("load_cb{slot}({}u, {}, {part}u)", word(at), shift.absent(Absent::Omitted, "vec4<u32>()")),
                None => none(),
            },
            Place::Table(_) if self.code.table.is_empty() => none(),
            Place::Table(at) => format!("load_table({}u, {}, {part}u)", word(at), shift.absent(Absent::Omitted, "vec4<u32>()")),
            Place::Depth => String::from("depth"),
        }
    }

    /// 番号に足す値の式。
    ///
    /// # 契約
    /// - 後: レジスタの要素の値 @test(every_step_becomes_valid_wgsl)
    pub(super) fn shift(&self, moved: Moved) -> String {
        self.stored(Place::Temp(moved.temp), None, moved.part)
    }

    /// 読む引数 `read` の要素 `part` の式。
    ///
    /// # 契約
    /// - 後: 並べ替え・番号のずれ・絶対値・符号の順に求める式 @test(every_step_becomes_valid_wgsl)
    pub(super) fn read(&self, read: &Read, part: usize) -> String {
        let value = match &read.value {
            // 即値は関数を通す。定数の式にすると、GPU の側は折り返しや 32 以上のずれを拒む。
            Value::Literal(parts) => format!("given_word({}u)", parts.get(part).copied().absent(Absent::PastEnd, 0)),
            Value::Register { place, moved, parts } => {
                let shift = moved.map(|moved| self.shift(moved));
                self.stored(*place, shift.as_deref(), parts.get(part).copied().absent(Absent::PastEnd, 0))
            }
        };
        match (read.absolute, read.negative) {
            (false, false) => value,
            (false, true) => format!("negated({value})"),
            (true, false) => format!("magnitude({value})"),
            (true, true) => format!("negative_magnitude({value})"),
        }
    }

    /// 引数二つの命令。
    ///
    /// # 契約
    /// - 後: `run.rs` の同じ命令と同じ引数の読み方の文 @test(every_step_becomes_valid_wgsl)
    pub(super) fn two(&mut self, op: Binary, to: &Write, reads: [&Read; 2]) {
        self.parts(to, |made, part| {
            let [a, b] = operands(op, reads, |read| made.read(read, part), |read| made.integer(read, part));
            binary(op, &a, &b)
        });
    }

    /// 整数として読む引数 `read` の要素 `part` の式。
    ///
    /// # 契約
    /// - 後: `run.rs` の `integer` と同じ値の式 @test(every_step_becomes_valid_wgsl)
    pub(super) fn integer(&self, read: &Read, part: usize) -> String {
        let value = self.read(&Read { negative: false, ..*read }, part);
        if read.negative { unary(Unary::Negate, &value) } else { value }
    }

    /// 二つの書く先の命令。両方の値を求めてから書く。
    ///
    /// # 契約
    /// - 後: `run.rs` の `both` と同じ順の文 @test(every_step_becomes_valid_wgsl)
    pub(super) fn both<F: Fn(&Self, usize) -> [String; 2]>(&mut self, to: [&Write; 2], act: F) {
        self.line(format_args!("{{"));
        for part in 0..PARTS {
            let [first, second] = act(self, part);
            self.line(format_args!("let pair0_{part} = {first};"));
            self.line(format_args!("let pair1_{part} = {second};"));
        }
        for (at, to) in to.into_iter().enumerate() {
            self.write(to, &core::array::from_fn(|part| format!("pair{at}_{part}")));
        }
        self.line(format_args!("}}"));
    }

    /// 条件 `test` の、真偽が `wanted` の並びの式。
    ///
    /// # 契約
    /// - 後: 0 でないことが `wanted` に等しい並びは全てのビットが 1 @test(every_step_becomes_valid_wgsl)
    pub(super) fn passes(&self, wanted: bool, test: &Read) -> String {
        let relation = if wanted { "!=" } else { "==" };
        format!("truth({} {relation} vec4<u32>())", self.read(test, 0))
    }

    /// 書く引数 `to` へ、要素ごとの値の式 `values` を書く。
    ///
    /// # 契約
    /// - 後: 覆いの要素の、続いている並びだけを変える文。並びの外は書かない @test(every_step_becomes_valid_wgsl)
    pub(super) fn write(&mut self, to: &Write, values: &[String; PARTS]) {
        let Some(place) = to.place else { return };
        self.line(format_args!("{{"));
        if let Some(moved) = to.moved {
            let shift = self.shift(moved);
            self.line(format_args!("let shift = {shift};"));
        }
        // 全ての値を求めてから書く (書く先を読む命令も、前の値を読む)。
        for (part, (value, wanted)) in values.iter().zip(to.mask).enumerate() {
            if wanted {
                let value = if to.saturate { format!("unit({value})") } else { value.clone() };
                self.line(format_args!("let new{part} = {value};"));
            }
        }
        for (part, wanted) in to.mask.into_iter().enumerate() {
            if !wanted {
                continue;
            }
            let (file, at) = match place {
                Place::Temp(at) => (File::Temp, at),
                Place::Output(at) => (File::Output, at),
                Place::Array(array, at) => (File::Array(array), at),
                Place::Depth => {
                    self.line(format_args!("depth = choose(live, new{part}, depth);"));
                    continue;
                }
                Place::Input(_) | Place::Constant(..) | Place::Table(_) => continue,
            };
            let (name, len) = self.file(file);
            if len == 0 {
                continue;
            }
            if to.moved.is_some() {
                self.line(format_args!("store_{name}({}u, shift, {part}u, new{part}, live);", word(at)));
            } else if at < len {
                self.line(format_args!("{name}[{at}][{part}] = choose(live, new{part}, {name}[{at}][{part}]);"));
            }
        }
        self.line(format_args!("}}"));
    }

    /// 要素ごとに `act` で求めた値を `to` へ書く。
    ///
    /// # 契約
    /// - 後: 覆いの要素だけの式を作る @test(every_step_becomes_valid_wgsl)
    pub(super) fn parts<F: Fn(&Self, usize) -> String>(&mut self, to: &Write, act: F) {
        let mut values = [const { String::new() }; PARTS];
        for (part, (value, wanted)) in values.iter_mut().zip(to.mask).enumerate() {
            if wanted {
                *value = act(self, part);
            }
        }
        self.write(to, &values);
    }

    /// 標本の命令。
    ///
    /// # 契約
    /// - 後: 並べ替えた標本を書く文 @test(every_step_becomes_valid_wgsl)
    pub(super) fn sample(&mut self, sample: &Sample) {
        let at: [String; PARTS] = core::array::from_fn(|part| self.read(&sample.at, part));
        let view = word(sample.view);
        let (given, level) = match &sample.lod {
            Lod::Slopes => (false, String::from("vec4<u32>()")),
            Lod::Given(level) => (true, self.read(level, 0)),
            Lod::Zero => (true, String::from("vec4<u32>()")),
            Lod::Biased(bias) => {
                let bias = self.read(bias, 0);
                (true, format!("biased_levels({view}u, Reg({}), {bias})", at.join(", ")))
            }
            Lod::Gradients(across, down) => {
                let [across, down] = [across, down].map(|gradient| core::array::from_fn::<String, PARTS, _>(|part| self.read(gradient, part)).join(", "));
                (true, format!("gradient_levels({view}u, Reg({}), Reg({across}), Reg({down}))", at.join(", ")))
            }
        };
        self.line(format_args!("{{ let found = sample({view}u, {}u, Reg({}), {given}, {level});", word(sample.sampler), at.join(", ")));
        let values = sample.parts.map(|part| format!("found[{}]", part.min(PARTS.saturating_sub(1))));
        self.write(&sample.to, &values);
        self.line(format_args!("}}"));
    }
}
