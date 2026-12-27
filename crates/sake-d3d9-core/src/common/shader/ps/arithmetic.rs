//! 算術の命令を読み、枠を数えて確かめる。

use super::*;

impl Reader {
    pub(super) fn arithmetic(&mut self, minor: Minor, token: u32, operands: &[u32]) -> Result<(), Fault> {
        let (code, paired) = (token & !COISSUE, token & COISSUE != 0);
        if !matches!(code, 1..=5 | 8 | 9 | 18 | 80 | 88 | BEM) {
            return Err(Fault::Unmeasured);
        }
        let (&to, sources) = operands.split_first().ok_or(Fault::Invalid)?;
        let sources = sources.iter().map(|&token| operand(minor, token)).collect::<Result<Vec<_>, _>>()?;
        let operation = match (code, sources.as_slice()) {
            (1, &[a]) => Operation::Move(a),
            (2, &[a, b]) => Operation::Add(a, b),
            (3, &[a, b]) => Operation::Subtract(a, b),
            (4, &[a, b, c]) => Operation::MultiplyAdd(a, b, c),
            (5, &[a, b]) => Operation::Multiply(a, b),
            (8, &[a, b]) => Operation::Dot3(a, b),
            (9, &[a, b]) if minor >= Minor::Two => Operation::Dot4(a, b),
            (18, &[a, b, c]) => Operation::Interpolate(a, b, c),
            (80, &[a, b, c]) => Operation::Above(a, b, c),
            (88, &[a, b, c]) if minor >= Minor::Two => Operation::Positive(a, b, c),
            (BEM, &[a, b]) if minor == Minor::Four => Operation::Bump(a, b),
            _ => return Err(Fault::Invalid),
        };
        let (kind, number) = named(to);
        let held = match (kind, minor) {
            (0, _) if number < TEMPS && (minor == Minor::Four || number < 2) => Register::Temp(number),
            (3, Minor::One | Minor::Two | Minor::Three) => Register::Texture(number),
            _ => return Err(Fault::Invalid),
        };
        let mask = u8::try_from(to >> 16 & 0xF).or(Err(Fault::Invalid))?;
        let masked = match minor {
            Minor::Four => mask != 0,
            Minor::One | Minor::Two | Minor::Three => matches!(mask, ALL | RGB | ALPHA),
        };
        if !masked || (matches!(operation, Operation::Dot3(..)) && minor != Minor::Four && mask == ALPHA) {
            return Err(Fault::Invalid);
        }
        // t# への書き込みは、tex で読んだ t# の全ての成分への物だけを測った。
        if let Register::Texture(number) = held
            && (mask != ALL || number >= TEXTURES || !self.program.fetches.iter().any(|fetch| matches!(fetch, Fetch::Sample { to, .. } | Fetch::Coordinate { to, .. } | Fetch::Dependent { to, .. } if *to == held)))
        {
            return Err(Fault::Unmeasured);
        }
        let saturate = match to >> 20 & 0xF {
            0 => false,
            1 => true,
            _ => return Err(Fault::Invalid),
        };
        let scale = match (to >> 24 & 0xF, minor) {
            (0, _) => Scale::One,
            (1, _) => Scale::Twice,
            (2, _) => Scale::Four,
            (15, _) => Scale::Half,
            (3, Minor::Four) => Scale::Eight,
            (14, Minor::Four) => Scale::Quarter,
            (13, Minor::Four) => Scale::Eighth,
            _ => return Err(Fault::Invalid),
        };
        // ps_1_3 まで、並べた二つ目のアルファの cnd は、条件を読まずに二つ目の引数を取る。
        let operation = match operation {
            Operation::Above(_, taken, _) if paired && minor != Minor::Four && mask == ALPHA => Operation::Move(taken),
            Operation::Above(..)
            | Operation::Positive(..)
            | Operation::Move(..)
            | Operation::Add(..)
            | Operation::Subtract(..)
            | Operation::Multiply(..)
            | Operation::MultiplyAdd(..)
            | Operation::Dot3(..)
            | Operation::Dot4(..)
            | Operation::Interpolate(..)
            | Operation::Bump(..) => operation,
        };
        let step = Step { operation, to: held, mask, saturate, scale };
        if paired {
            // 並べられるのは、片方が .rgb で他方が .a の二つ。dp4 は並べられず、dp3 は .rgb の側だけ。
            let first = match self.program.steps.last() {
                Some(&Issue { first, second: None }) => first,
                Some(&Issue { second: Some(_), .. }) | None => return Err(Fault::Invalid),
            };
            let apart = matches!((first.mask, step.mask), (RGB, ALPHA) | (ALPHA, RGB));
            let fits = |step: Step| match step.operation {
                Operation::Dot4(..) => false,
                Operation::Dot3(..) => step.mask == RGB,
                Operation::Move(..) | Operation::Add(..) | Operation::Subtract(..) | Operation::Multiply(..) | Operation::MultiplyAdd(..) | Operation::Interpolate(..) | Operation::Above(..) | Operation::Positive(..) | Operation::Bump(..) => true,
            };
            if !apart || !fits(first) || !fits(step) {
                return Err(Fault::Invalid);
            }
            // 二つ目は、一つ目が書く前の値を読む。
            let after = (std::mem::replace(&mut self.temps, self.before.0), std::mem::replace(&mut self.textures, self.before.1));
            let read = self.check(minor, operation, &sources, mask);
            (self.temps, self.textures) = after;
            read?;
            self.count(minor, cost(minor, operation).saturating_sub(cost(minor, first.operation)), operation)?;
        } else {
            self.before = (self.temps, self.textures);
            self.check(minor, operation, &sources, mask)?;
            self.count(minor, cost(minor, operation), operation)?;
        }
        let written = self.written(held).ok_or(Fault::Invalid)?;
        written.lanes |= mask;
        written.saturated = if saturate { written.saturated | mask } else { written.saturated & !mask };
        match self.program.steps.last_mut() {
            Some(issue) if paired => issue.second = Some(step),
            Some(_) | None => self.program.steps.push(Issue { first: step, second: None }),
        }
        Ok(())
    }

    /// 枠と、演算の数の上限。
    pub(super) fn count(&mut self, minor: Minor, slots: u32, operation: Operation) -> Result<(), Fault> {
        match operation {
            Operation::Positive(..) if minor != Minor::Four => self.compares = self.compares.saturating_add(1),
            Operation::Dot4(..) => self.dots = self.dots.saturating_add(1),
            Operation::Positive(..)
            | Operation::Move(..)
            | Operation::Add(..)
            | Operation::Subtract(..)
            | Operation::Multiply(..)
            | Operation::MultiplyAdd(..)
            | Operation::Dot3(..)
            | Operation::Interpolate(..)
            | Operation::Above(..)
            | Operation::Bump(..) => {}
        }
        self.slots = self.slots.saturating_add(slots);
        if self.slots > SLOTS || self.compares > 3 || (minor != Minor::Four && self.dots > 4) {
            return Err(Fault::Invalid);
        }
        Ok(())
    }

    /// 引数の組み合わせ。
    pub(super) fn check(&mut self, minor: Minor, operation: Operation, sources: &[Operand], mask: u8) -> Result<(), Fault> {
        let mut constants = 0_u8;
        for source in sources {
            if let Register::Constant(index) = source.register {
                constants |= 1_u8.unbounded_shl(u32::clamped(index));
            }
            let need = match operation {
                Operation::Dot3(..) => RGB,
                Operation::Dot4(..) => ALL,
                Operation::Move(..) | Operation::Add(..) | Operation::Subtract(..) | Operation::Multiply(..) | Operation::MultiplyAdd(..) | Operation::Interpolate(..) | Operation::Above(..) | Operation::Positive(..) | Operation::Bump(..) => mask,
            };
            self.readable(minor, *source, need)?;
        }
        if constants.count_ones() > 2 {
            return Err(Fault::Invalid);
        }
        let refused = minor != Minor::Four
            && match operation {
                Operation::Interpolate(share, ..) => !matches!(share.modifier, Modifier::Plain | Modifier::Complement),
                Operation::Above(test, ..) => test != (Operand { register: Register::Temp(0), replicate: Some(3), modifier: Modifier::Plain }),
                Operation::Move(..) | Operation::Add(..) | Operation::Subtract(..) | Operation::Multiply(..) | Operation::MultiplyAdd(..) | Operation::Dot3(..) | Operation::Dot4(..) | Operation::Positive(..) | Operation::Bump(..) => false,
            };
        if refused {
            return Err(Fault::Invalid);
        }
        Ok(())
    }
}
