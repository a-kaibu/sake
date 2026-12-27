//! ファイルから翻訳する呼び出し。
use super::*;

/// D3DCompileFromFile の待っていること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Filing {
    /// ANSI にした名前の長さ。
    #[save(1)]
    Length,
    /// ANSI にした名前。
    #[save(2)]
    Name,
    /// ファイルの中身。
    #[save(3)]
    Load(#[save(1)] Reading),
}

/// D3DCompileFromFile の途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct FromFile {
    /// UTF-16 の名前の番地。
    #[save(1)]
    wide: u32,
    /// ANSI にした名前。
    #[save(2)]
    name: Vec<u8>,
    /// 引数。
    #[save(3)]
    asked: Asked,
    /// 待っていること。
    #[save(4)]
    filing: Filing,
}

/// D3DCompileFromFile — ファイルのソースを翻訳する。
///
/// # 契約
/// - 拒む: [`FromFile::returned`] の拒むもの
/// - 後: 名前を ANSI にし、読む者だけを許して開き、全体を読んでから翻訳する。読めない名前は access violation @test(sake::guests d3dcompargs::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (Va, Va, Va, Va, Va, Flags, Flags, Va, Va)) -> Result<Reply, End>)]
pub(super) fn d3d_compile_from_file(ctx: &mut Ctx<'_, '_, D3dcompiler>, (wide, defines, include, entry, target, flags, effect, code, errors): (Va, Va, Va, Va, Va, Flags, Flags, Va, Va)) -> Result<Reply, End> {
    let wide = wide.get();
    if let Err(raised) = wide_ends(ctx, wide)? {
        return Ok(raised);
    }
    let asked = Asked { given: Given { name: 0, defines: defines.get(), include: include.get(), code, errors }, entry: entry.get(), target: target.get(), flags: flags.0, effect: effect.0, rival: None };
    FromFile { wide, name: Vec::new(), asked, filing: Filing::Length }.convert(ctx, 0)
}

impl FromFile {
    /// 名前を ANSI の `room` バイトに変える呼び出し。
    ///
    /// # 契約
    /// - 拒む: 入口が尽きたら `Unsupported`
    /// - 後: WideCharToMultiByte の呼び出し @test(sake::guests d3dcompargs::the_default_host_matches_windows)
    /// - 失敗: 変えうる ctx — 新しい入口を足した後で範囲を超えると分かる
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>, u32) -> Result<Reply, End>)]
    pub(super) fn convert(self, ctx: &mut Ctx<'_, '_, D3dcompiler>, room: u32) -> Result<Reply, End> {
        let to = if room == 0 { Arg::Value(0) } else { Arg::Block(vec![0; host_len(room)]) };
        let args = vec![Arg::Value(0), Arg::Value(0), Arg::Value(self.wide), Arg::Value(u32::MAX), to, Arg::Value(room), Arg::Value(0), Arg::Value(0)];
        call(ctx, Target::Kernel("WideCharToMultiByte"), args, Task::Compile(Box::new(self)))
    }

    /// 待っていた関数が `result` で戻った続き。
    ///
    /// # 契約
    /// - 拒む: [`translate`] の拒むもの
    /// - 後: 名前を変えられなければ E_FAIL、読めなければ Win32 のエラーの HRESULT で、どちらも出力先は元のまま。読めれば [`translate`] の答え @test(sake::guests d3dcompargs::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>, u32, &[Vec<u8>]) -> Result<Reply, End>)]
    pub(in crate::d3dcompiler) fn returned(mut self, ctx: &mut Ctx<'_, '_, D3dcompiler>, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        let step = match self.filing {
            Filing::Length | Filing::Name if result == 0 => return Ok(Reply::Return(E_FAIL)),
            Filing::Length => {
                self.filing = Filing::Name;
                return self.convert(ctx, result);
            }
            Filing::Name => {
                self.name.clone_from(contents.last().ok_or(broken("ANSI の名前"))?);
                Reading::start(Name::Wide(self.wide))
            }
            Filing::Load(reading) => reading.returned(ctx, result, contents)?,
        };
        match step {
            Step::Call(target, args, reading) => {
                self.filing = Filing::Load(reading);
                call(ctx, target, args, Task::Compile(Box::new(self)))
            }
            Step::Done(Ok(text)) => translate(ctx, Source::File { text, name: self.name }, self.asked),
            Step::Done(Err(error)) => Ok(Reply::Return(failure(error))),
        }
    }
}
