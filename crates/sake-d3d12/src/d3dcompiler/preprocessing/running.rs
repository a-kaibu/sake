//! 前処理を一段ずつ進める。
use super::*;

impl Preprocessing {
    /// 待っていた関数が `result` で戻った続き。
    ///
    /// # 契約
    /// - 拒む: Windows の答えの決まらない前処理と、読めない取り込みの中身は `Unsupported`。ID3DInclude の表が読めなければ access violation
    /// - 後: 取り込みを足して前処理をやり直し、要る呼び出しをするか終わる @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>, u32, &[Vec<u8>]) -> Result<Reply, End>)]
    pub(in crate::d3dcompiler) fn returned(mut self, ctx: &mut Ctx<'_, '_, D3dcompiler>, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        match core::mem::replace(&mut self.stage, Stage::Opening) {
            Stage::Naming => {
                if (1..NAME_ROOM).contains(&result) {
                    let full = contents.last().ok_or(state("完全な名前"))?;
                    self.input.name = full.iter().copied().take_while(|&byte| byte != 0).collect();
                }
                self.start(ctx)
            }
            Stage::Closing(outcome) => self.advance(ctx, outcome),
            Stage::Opening => {
                let word = |at: usize| contents.get(at).and_then(|bytes| bytes.first_chunk::<4>()).map(|bytes| u32::from_le_bytes(*bytes)).ok_or(state("取り込みの答え"));
                let (place, size) = (word(1)?, word(2)?);
                let text = if result.cast_signed() < 0 {
                    None
                } else {
                    Some(bytes(ctx, place, size).or_unsupported(PREPROCESS, super::super::cases::D3dcompilerCase::UnreadableInclude)?)
                };
                self.places.push(place);
                self.given.push(text.as_deref().map(sealed));
                self.start(ctx)
            }
            Stage::Loading { reading, other } => {
                let step = reading.returned(ctx, result, contents)?;
                self.loaded(ctx, step, other)
            }
        }
    }

    /// 今ある取り込みで、初めから前処理をする。
    ///
    /// # 契約
    /// - 拒む: Windows の答えの決まらない前処理は `Unsupported`。[`Preprocessing::advance`] の拒むもの
    /// - 後: [`Preprocessing::advance`] の答え @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>) -> Result<Reply, End>)]
    pub(super) fn start(self, ctx: &mut Ctx<'_, '_, D3dcompiler>) -> Result<Reply, End> {
        let outcome = match &self.goal {
            Goal::Text => run(&self.input, &self.given).map_err(|refusal| unsupported(PREPROCESS, super::super::cases::D3dcompilerCase::from(refusal)))?,
            Goal::Shader(translation) => match translation.outcome(ctx, &self.input, &self.given)? {
                Ok(outcome) => outcome,
                Err(reply) => return Ok(reply),
            },
        };
        self.advance(ctx, outcome)
    }

    /// 前処理の答え `outcome` を受けて、閉じるソースを閉じ、要る取り込みを頼むか、終わる。
    ///
    /// # 契約
    /// - 拒む: [`Preprocessing::finish`] の拒むもの。ID3DInclude の表が読めなければ access violation
    /// - 後: 閉じる呼び出しは、次に開く前か答えを渡す前に、閉じる順に行う。中身が NULL のソースは閉じない @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>, Outcome) -> Result<Reply, End>)]
    pub(super) fn advance(mut self, ctx: &mut Ctx<'_, '_, D3dcompiler>, outcome: Outcome) -> Result<Reply, End> {
        while let (Handler::Guest(object), Some(&index)) = (self.handler, outcome.closed.get(self.closed)) {
            self.closed = self.closed.saturating_add(1);
            let place = self.places.get(index).copied().ok_or(state("閉じるソース"))?;
            if place == 0 {
                continue;
            }
            self.stage = Stage::Closing(outcome);
            return self.ask(ctx, object, CLOSE, vec![Arg::Value(object), Arg::Value(place)]);
        }
        let Verdict::Open(Request { name, system, parent }) = outcome.verdict else { return self.finish(ctx, outcome) };
        match self.handler {
            Handler::Guest(object) => {
                let parent = match parent {
                    Some(index) => *self.places.get(index).ok_or(state("取り込む側のソース"))?,
                    None => 0,
                };
                let name = Arg::Block([name.as_slice(), b"\0"].concat());
                let args = vec![Arg::Value(object), Arg::Value(u32::from(system)), name, Arg::Value(parent), Arg::Block(vec![0; 4]), Arg::Block(vec![0; 4])];
                self.stage = Stage::Opening;
                self.ask(ctx, object, OPEN, args)
            }
            Handler::Standard | Handler::Absent => {
                // 標準の取り込みは、名前の書き方に関わらず、まず最初のソースのディレクトリから探す。
                let size = self.input.name.iter().rposition(|&byte| byte == b'\\').map(|at| at.saturating_add(1)).absent(Absent::NotFound, 0);
                let folder = self.input.name.get(..size).absent_default(Absent::PastEnd);
                let near = [folder, &name].concat();
                self.loaded(ctx, Reading::start(Name::Narrow(near)), Some(name))
            }
        }
    }

    /// ID3DInclude `object` の、表の `slot` 番目の方法を引数 `args` で呼ぶ。
    ///
    /// # 契約
    /// - 拒む: 表が読めなければ access violation
    /// - 後: 方法の呼び出し @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>, u32, u32, Vec<Arg>) -> Result<Reply, End>)]
    pub(super) fn ask(self, ctx: &mut Ctx<'_, '_, D3dcompiler>, object: u32, slot: u32, args: Vec<Arg>) -> Result<Reply, End> {
        match ctx.method_at(ComObject(object), slot)? {
            Ok(target) => call(ctx, Target::At(target), args, Task::Preprocess(Box::new(self))),
            Err(reply) => Ok(reply),
        }
    }

    /// 標準の取り込みを `step` へ進める。開けなければ、次は名前 `other` で探す。
    ///
    /// # 契約
    /// - 拒む: [`Preprocessing::start`] の拒むもの
    /// - 後: どちらの名前でも開けなければ、開けなかった取り込み @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>, Step, Option<Vec<u8>>) -> Result<Reply, End>)]
    pub(super) fn loaded(mut self, ctx: &mut Ctx<'_, '_, D3dcompiler>, step: Step, other: Option<Vec<u8>>) -> Result<Reply, End> {
        let (step, other) = match (step, other) {
            (Step::Done(Err(_)), Some(name)) => (Reading::start(Name::Narrow(name)), None),
            (step, other) => (step, other),
        };
        match step {
            Step::Call(target, args, reading) => {
                self.stage = Stage::Loading { reading, other };
                call(ctx, target, args, Task::Preprocess(Box::new(self)))
            }
            Step::Done(read) => {
                self.places.push(0);
                self.given.push(read.ok().as_deref().map(sealed));
                self.start(ctx)
            }
        }
    }

    /// 前処理の答え `outcome` を出力先に書く。
    ///
    /// # 契約
    /// - 拒む: 作れない ID3DBlob なら `End`。出力先に書けなければ access violation
    /// - 後: 済んだときだけ答えの文を書く。誤りの文は、無ければ NULL を書く。最後のエラーは 0 @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 失敗: 変えうる ctx — 一方だけを書いて止まる
    #[flux_rs::spec(fn(&Self, &mut Ctx<D3dcompiler>, Outcome) -> Result<Reply, End>)]
    pub(super) fn finish(&self, ctx: &mut Ctx<'_, '_, D3dcompiler>, outcome: Outcome) -> Result<Reply, End> {
        ctx.set_last_error(WinError::SUCCESS)?;
        let (answer, silent) = match outcome.verdict {
            Verdict::Done(text) => {
                if let Err(reply) = blob::put(ctx, self.code, &text)? {
                    return Ok(reply);
                }
                (S_OK, false)
            }
            Verdict::Made { result, code } => {
                // 容器の出力先は、文の出力先と違って省ける
                if let Some(code) = code
                    && self.code.get() != 0
                    && let Err(reply) = blob::put(ctx, self.code, &code)?
                {
                    return Ok(reply);
                }
                (result, false)
            }
            Verdict::Defines => (BAD_DEFINES, false),
            Verdict::Failed => (E_FAIL, false),
            Verdict::Invalid => (E_INVALIDARG, true),
            Verdict::Long => (failure(INSUFFICIENT_BUFFER), true),
            Verdict::Open(_) => return Err(state("取り込みの済んでいない前処理")),
        };
        if self.errors.get() == 0 {
            return Ok(Reply::Return(answer));
        }
        let written = if silent || outcome.errors.is_empty() {
            ctx.write_or_raise(self.errors, &[0; 4])?
        } else {
            blob::put(ctx, self.errors, &[outcome.errors.as_slice(), b"\0"].concat())?
        };
        Ok(match written {
            Ok(()) => Reply::Return(answer),
            Err(reply) => reply,
        })
    }
}
