//! 命令を一つずつ読んで段を作る。

use super::*;
use super::super::{Form, TexelLoad, SizeAsk, Answer};

impl Reader {
    /// 一番内の開いた命令 `at` の飛び先を、今の次の命令にする。
    ///
    /// # 契約
    /// - 拒む: 飛び先を持つ命令でなければ `None`
    /// - 後: `at` は次に足す命令へ飛ぶ @test(jumps_meet_their_ends)
    pub(super) fn land(&mut self, at: usize) -> Option<()> {
        let next = self.code.steps.len();
        if let Step::If(_, _, to) | Step::Else(to) = self.code.steps.get_mut(at)? {
            *to = next;
            return Some(());
        }
        None
    }

    /// 繰り返しの中なら `Some`。
    fn looping(&self) -> Option<()> {
        self.open.iter().any(|at| self.code.steps.get(*at) == Some(&Step::Loop)).then_some(())
    }

    /// 口の種類と番号の指す、並べ方が `fits` を満たすバッファ。
    ///
    /// # 契約
    /// - 拒む: 宣言の無い口か、並べ方が合わなければ `None`
    /// - 後: 口と構造のバイト数 @test(a_compute_shader_is_read)
    pub(super) fn declared<F: Fn(Layout) -> bool>(&self, operand: &Operand, fits: F) -> Option<Source> {
        let slot = u32::try_from(operand.slot()?).ok()?;
        // 型のある順番の無い見え方は、口の並びにだけ宣言が在る。
        let bindings = self.code.bindings();
        let (space, layout) = match bits(operand.token, 12, 8) {
            7 => (Space::Read, bindings.iter().find(|binding| !binding.written && binding.slot == slot)?.layout),
            30 => (Space::Written, bindings.iter().find(|binding| binding.written && binding.slot == slot)?.layout),
            31 => (Space::Shared, self.code.shared.iter().find(|shared| shared.slot == slot)?.layout),
            _ => return None,
        };
        let stride = match layout {
            Layout::Structured(stride) => stride,
            Layout::Typed | Layout::Raw => 4,
        };
        fits(layout).then_some(Source { space, slot, stride })
    }

    /// 次の読む相手のバッファと、語の並べ替え。
    ///
    /// # 契約
    /// - 拒む: 合うバッファでなければ `None`
    /// - 後: 口と並べ替え @test(a_compute_shader_is_read)
    /// - 失敗: 変えうる words — 途中まで読む
    pub(super) fn source<F: Fn(Layout) -> bool>(&self, words: &mut Tokens<'_>, fits: F) -> Option<(Source, [usize; PARTS])> {
        let operand = Operand::read(words)?;
        Some((self.declared(&operand, fits)?, operand.parts()?))
    }

    /// 次の書く相手のバッファと、書く語の数。
    ///
    /// # 契約
    /// - 拒む: 順番の無い見え方の合うバッファでないか、覆いが x から続く要素でなければ `None`
    /// - 後: 口と数 @test(a_compute_shader_is_read)
    /// - 失敗: 変えうる words — 途中まで読む
    pub(super) fn target<F: Fn(Layout) -> bool>(&self, words: &mut Tokens<'_>, fits: F) -> Option<(Source, usize)> {
        let operand = Operand::read(words)?;
        let count = match bits(operand.token, 4, 4) {
            0x1 => 1,
            0x3 => 2,
            0x7 => 3,
            0xF => 4,
            _ => return None,
        };
        let source = self.declared(&operand, fits)?;
        (source.space != Space::Read).then_some((source, count))
    }

    /// 頭の語 `token` の命令を読む。
    ///
    /// # 契約
    /// - 拒む: 受けない命令か引数、釣り合わない条件と繰り返しなら `None`
    /// - 後: 命令を足した @test(the_used_shaders_are_read) @test(jumps_meet_their_ends)
    /// - 失敗: 変えうる self, words — 途中まで読む
    pub(super) fn step(&mut self, token: u32, words: &mut Tokens<'_>) -> Option<()> {
        let (opcode, saturate, wanted) = (token & 0x7FF, bits(token, 13, 1) == 1, bits(token, 18, 1) == 1);
        let here = self.code.steps.len();
        let step = if let Some(op) = unary(opcode) {
            let (to, from) = (write(words, saturate)?, read(words)?);
            // 画面の差は画素の段だけにある。
            if op.slopes() && self.code.stage != Stage::Pixel {
                return None;
            }
            // 整数を読む命令の符号の印は、値を読むときの印とは別の計算になる。
            if op.integral() && (from.negative || from.absolute) {
                return None;
            }
            Step::One(op, to, from)
        } else if let Some(op) = binary(opcode) {
            let step = (write(words, saturate)?, read(words)?, read(words)?);
            // 整数の命令の符号の印は 2 の補数で、値を読むときの印とは別の計算になる。
            if op.integral() && (step.1.absolute || step.2.absolute) {
                return None;
            }
            if op == Binary::AddInt && !step.1.negative && step.2.negative {
                Step::Two(Binary::SubtractInt, step.0, step.1, Read { negative: false, ..step.2 })
            } else {
                Step::Two(op, step.0, step.1, step.2)
            }
        } else {
            match opcode {
                13 if self.code.stage != Stage::Compute => {
                    self.code.discards = true;
                    Step::Discard(wanted, read(words)?)
                }
                15 => Step::Dot(2, write(words, saturate)?, read(words)?, read(words)?),
                16 => Step::Dot(3, write(words, saturate)?, read(words)?, read(words)?),
                17 => Step::Dot(4, write(words, saturate)?, read(words)?, read(words)?),
                50 => Step::Mad(write(words, saturate)?, read(words)?, read(words)?, read(words)?),
                35 | 82 => Step::IntMad(write(words, saturate)?, integer(words)?, integer(words)?, integer(words)?),
                77 => {
                    let (sine, cosine) = (write(words, saturate)?, write(words, saturate)?);
                    if sine.moved.is_some() || cosine.moved.is_some() {
                        return None;
                    }
                    Step::SinCos(sine, cosine, read(words)?)
                }
                38 | 81 => {
                    let (high, low) = paired(words, saturate)?;
                    Step::Product(opcode == 38, high, low, integer(words)?, integer(words)?)
                }
                78 => {
                    let (quotient, rest) = paired(words, saturate)?;
                    Step::Quotient(quotient, rest, integer(words)?, integer(words)?)
                }
                55 => Step::Choose(write(words, saturate)?, read(words)?, read(words)?, read(words)?),
                31 => {
                    self.open.push(here);
                    Step::If(wanted, read(words)?, 0)
                }
                18 => {
                    let start = self.open.pop()?;
                    self.open.push(here);
                    self.code.steps.push(Step::Else(0));
                    let Step::If(..) = self.code.steps.get(start)? else { return None };
                    // 合う画素の無い条件は、替わる命令から続ける。
                    let Some(Step::If(_, _, to)) = self.code.steps.get_mut(start) else { return None };
                    *to = here;
                    return Some(());
                }
                21 => {
                    let start = self.open.pop()?;
                    self.land(start)?;
                    Step::EndIf
                }
                48 => {
                    self.open.push(here);
                    Step::Loop
                }
                2 | 7 => {
                    let exit = if opcode == 2 { Exit::Loop } else { Exit::Round };
                    self.looping()?;
                    Step::Leave(exit, None)
                }
                3 | 8 => {
                    let exit = if opcode == 3 { Exit::Loop } else { Exit::Round };
                    self.looping()?;
                    Step::Leave(exit, Some((wanted, read(words)?)))
                }
                63 => Step::Leave(Exit::Shader, Some((wanted, read(words)?))),
                22 => {
                    let start = self.open.pop()?;
                    let Step::Loop = self.code.steps.get(start)? else { return None };
                    Step::EndLoop(start.checked_add(1)?)
                }
                62 if self.open.is_empty() => Step::Return,
                62 => Step::Leave(Exit::Shader, None),
                164 => {
                    let to = Operand::read(words)?;
                    let slot = to.slot()?;
                    // 順番の無い見え方で、四つの要素を書くものだけ。
                    if bits(to.token, 12, 8) != 30 || bits(to.token, 4, 4) != 0xF || !self.code.stores.contains(&u32::try_from(slot).ok()?) {
                        return None;
                    }
                    Step::Store(slot, integer(words)?, integer(words)?)
                }
                45 if self.code.stage != Stage::Compute => {
                    let to = write(words, saturate)?;
                    let at = integer(words)?;
                    let resource = Operand::read(words)?;
                    let view = resource.slot()?;
                    let form = self.code.form(u32::try_from(view).ok()?);
                    if matches!(form, Form::Cube | Form::Line | Form::Lines) {
                        return None;
                    }
                    Step::Texel(TexelLoad { to, at, view, parts: resource.parts()?, offset: self.offsets, form })
                }
                61 if self.code.stage != Stage::Compute => {
                    let to = write(words, saturate)?;
                    let level = integer(words)?;
                    let resource = Operand::read(words)?;
                    let view = resource.slot()?;
                    let slot = u32::try_from(view).ok()?;
                    // 宣言した口だけが次元を持つ。
                    if !self.code.views.contains(&slot) {
                        return None;
                    }
                    let answer = match bits(token, 11, 2) {
                        0 => Answer::Float,
                        1 => Answer::Reciprocal,
                        2 => Answer::Integer,
                        _ => return None,
                    };
                    Step::Size(SizeAsk { to, level, view, parts: resource.parts()?, form: self.code.form(slot), answer })
                }
                45 => {
                    let to = write(words, saturate)?;
                    let element = integer(words)?;
                    let (source, parts) = self.source(words, |layout| layout == Layout::Typed)?;
                    Step::Fetch(to, source, element, parts)
                }
                165 => {
                    let to = write(words, saturate)?;
                    let offset = integer(words)?;
                    let (source, parts) = self.source(words, |layout| layout == Layout::Raw)?;
                    Step::Load(to, source, ZERO, offset, parts)
                }
                167 => {
                    let to = write(words, saturate)?;
                    let (index, offset) = (integer(words)?, integer(words)?);
                    let (source, parts) = self.source(words, |layout| matches!(layout, Layout::Structured(_)))?;
                    Step::Load(to, source, index, offset, parts)
                }
                166 => {
                    let (source, count) = self.target(words, |layout| layout == Layout::Raw)?;
                    let offset = integer(words)?;
                    Step::Poke(source, count, ZERO, offset, integer(words)?)
                }
                168 => {
                    let (source, count) = self.target(words, |layout| matches!(layout, Layout::Structured(_)))?;
                    let (index, offset) = (integer(words)?, integer(words)?);
                    Step::Poke(source, count, index, offset, integer(words)?)
                }
                178 | 179 => {
                    let to = write(words, saturate)?;
                    let operand = Operand::read(words)?;
                    let source = self.declared(&operand, |layout| layout != Layout::Typed)?;
                    if source.space != Space::Written {
                        return None;
                    }
                    Step::Count(to, source.slot, opcode == 179)
                }
                58 => return Some(()),
                // sync: 組の糸を待たせる印が無い記憶の区切りは、糸を順に進めるここでは何もしない。
                138 | 139 => Step::Extract(opcode == 139, write(words, saturate)?, integer(words)?, integer(words)?, integer(words)?),
                140 => Step::Insert(write(words, saturate)?, integer(words)?, integer(words)?, integer(words)?, integer(words)?),
                169..=177 | 180..=189 if self.code.stage == Stage::Compute => self.atomic(opcode, saturate, words)?,
                190 if self.code.stage == Stage::Compute => {
                    if bits(token, 11, 1) == 0 {
                        return Some(());
                    }
                    Step::Meet
                }
                69..=74 if self.code.stage != Stage::Compute => {
                    let to = write(words, saturate)?;
                    let at = read(words)?;
                    let resource = Operand::read(words)?;
                    let sampler = Operand::read(words)?;
                    let (view, slot) = (resource.slot()?, sampler.slot()?);
                    let (lod, reference) = match opcode {
                        69 => (Lod::Slopes, None),
                        70 => (Lod::Slopes, Some(read(words)?)),
                        71 => (Lod::Zero, Some(read(words)?)),
                        73 => (Lod::Gradients(read(words)?, read(words)?), None),
                        74 => (Lod::Biased(read(words)?), None),
                        _ => (Lod::Given(read(words)?), None),
                    };
                    Step::Sample(Sample { to, at, view, parts: resource.parts()?, sampler: slot, lod, reference, moved: self.offsets })
                }
                _ => return None,
            }
        };
        self.code.steps.push(step);
        Some(())
    }
}
