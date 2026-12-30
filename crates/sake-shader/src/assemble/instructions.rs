//! 命令ごとの引数の読み方。

use super::*;

impl Assembler<'_> {
    /// `def c0, x, y, z, w`。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りか、数でない引数、印の付いた書き先なら `Halt`
    /// - 後: 命令の語・書き先・四つの単精度の数を足した @test(sake::guests asmps10::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 語を足した後で止まる
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Halt>)]
    pub(super) fn define(&mut self, line: u32) -> Result<(), Halt> {
        let target = self.operand()?;
        let mut values = [0; 4];
        for value in &mut values {
            self.comma()?;
            let Token::Number(number) = self.lexer.next()?.token else { return Err(Halt::Case(Refusal::UnmeasuredSource)) };
            *value = number.to_bits();
        }
        let Some((register, suffix)) = target else { return Ok(()) };
        if !suffix.is_empty() {
            return Err(Halt::Case(Refusal::UnmeasuredSource));
        }
        let fault = self.written.define(register)?;
        self.note(fault, line)?;
        self.words.extend([DEFINE, destination(register, Channels::ALL)]);
        self.words.extend(values);
        Ok(())
    }

    /// `tex t0`。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りか、印の付いた書き先なら `Halt`
    /// - 後: 命令の語と書き先を足した @test(sake::guests asmps10::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 語を読んだ後で止まる
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Halt>)]
    pub(super) fn sample(&mut self, line: u32) -> Result<(), Halt> {
        let Some((register, suffix)) = self.operand()? else { return Ok(()) };
        if !suffix.is_empty() {
            return Err(Halt::Case(Refusal::UnmeasuredSource));
        }
        let fault = self.written.sample(register)?;
        self.note(fault, line)?;
        self.words.extend([SAMPLE, destination(register, Channels::ALL)]);
        Ok(())
    }

    /// 計算の命令。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りか、測っていない印と選び方、測っていない誤りの重なりなら `Halt`
    /// - 後: 命令の語・書き先・読み元を足し、読み元・書き先の誤りを並べた @test(sake::guests asmps10::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 誤りを並べた後で止まる
    #[flux_rs::spec(fn(&mut Self, Operation, u32) -> Result<(), Halt>)]
    pub(super) fn compute(&mut self, operation: Operation, line: u32) -> Result<(), Halt> {
        let target = self.operand()?;
        self.comma()?;
        let first = self.operand()?;
        let second = if operation.takes_two() {
            self.comma()?;
            Some(self.operand()?)
        } else {
            None
        };
        // 範囲の外の登録のある命令は語にしない (誤りは並べた)。
        let (Some((target, suffix)), Some(first)) = (target, first) else { return Ok(()) };
        let second = match second {
            Some(None) => return Ok(()),
            Some(Some(second)) => Some(second),
            None => None,
        };
        let product = operation == Operation::Product;
        let mask = mask(suffix)?;
        match (mask, product) {
            (Channels::ALL | Channels::COLOR, _) | (Channels::ALPHA, false) => {}
            (Channels::ALPHA, true) => self.note(Some(Fault::ProductMask), line)?,
            (_, false) => self.note(Some(Fault::DestinationMask), line)?,
            (_, true) => return Err(Halt::Case(Refusal::UnmeasuredErrors)),
        }
        self.words.extend([operation.word(), destination(target, mask)]);
        for (index, (register, suffix)) in core::iter::once(first).chain(second).enumerate() {
            let alpha = match (selector(suffix)?, index) {
                (Selector::Whole, _) => false,
                (Selector::Alpha, _) => true,
                (Selector::Blue, 0) if mask != Channels::ALPHA => {
                    self.note(Some(Fault::BlueSelector), line)?;
                    false
                }
                (Selector::Color, 0) => {
                    self.note(Some(Fault::SourceSwizzle), line)?;
                    false
                }
                (Selector::Blue | Selector::Color, _) => return Err(Halt::Case(Refusal::UnmeasuredSource)),
            };
            let fault = self.written.read(register, reads(mask, Taken { alpha, product }))?;
            self.note(fault, line)?;
            self.words.push(source(register, alpha));
        }
        let fault = self.written.write(target, mask)?;
        self.note(fault, line)?;
        Ok(())
    }
}
