//! 別の DLL への頼みと、その答えの受け方。

use super::*;

/// 本体の処理の関数が葉の DLL に頼む口。頼めるのは、葉の DLL が定め ([`Leaf`]) に載せたことだけで、状態には触れられない。
pub struct Requests<'a, 'l>(&'a mut Loans<'l>);

impl<'a, 'l> Requests<'a, 'l> {
    /// `loans` の葉の DLL に頼む口。
    pub(in crate::win) const fn new(loans: &'a mut Loans<'l>) -> Self {
        Requests(loans)
    }

    /// クラス `class` の新しい物の、`iid` のポインタ。
    ///
    /// # 契約
    /// - 拒む: 物が答えない IID なら `None`。作り手の失敗は `End`
    /// - 後: [`Class::make`] の答え @test(sake::guests comdsound::the_default_host_matches_windows) @test(sake::guests wicfactory::the_default_host_matches_windows)
    pub fn make<D: DllState>(&mut self, ctx: &mut Ctx<'_, '_, D>, class: &Class, (api, iid): (&'static str, [u8; 16])) -> Result<Option<u32>, End> {
        let at = ctx.at();
        (class.make.0)(self.0, ctx.whole(), at, api, iid)
    }

    /// プロセスの最後の CoUninitialize を、受ける葉の DLL の全てに知らせる。
    ///
    /// # 契約
    /// - 後: 受ける DLL の [`Hooks::apartments_ended`] を一度ずつ呼ぶ @test(sake::guests wicthread::the_default_host_matches_windows)
    pub fn apartments_ended<D: DllState>(&mut self, ctx: &mut Ctx<'_, '_, D>) -> Result<(), End> {
        let at = ctx.at();
        for ended in ctx.core().leaves.hooks().filter_map(|hooks| hooks.apartments_ended) {
            ended(self.0, ctx.whole(), at)?;
        }
        Ok(())
    }

    /// 葉の DLL `dll` の export しない入口 `name` を、引数の語 `args` で呼ぶ ([`Leaf::entries`])。Windows で、本体の DLL が呼び出しの間だけ
    /// 読み込んで仕事を任せる関数に使う。
    ///
    /// # 契約
    /// - 拒む: 実行に入れた葉の DLL の入口でなければ `End`。入口の失敗は `End`
    /// - 後: 入口の答え @test(sake::guests pixfmt::the_default_host_matches_windows)
    pub fn entry<D: DllState>(&mut self, ctx: &mut Ctx<'_, '_, D>, (dll, name): (Dll, &str), args: &[u32]) -> Result<Reply, End> {
        let spec = ctx.core().leaves.entry(dll, name).ok_or(state("求めた入口が葉の DLL に無い"))?;
        let At { thread, eip } = ctx.at();
        let (win, env) = ctx.whole();
        (spec.call.0)(self.0, win, env, &Call { thread, eip, args, api: spec, form: Form::Stdcall })
    }

    /// プロセスが表の DLL `stem` を放したことを、その葉の DLL に知らせる。
    ///
    /// # 契約
    /// - 後: 受ける葉の DLL なら [`Hooks::unloaded`] を一度呼ぶ。他は何も変えない @test(sake::guests pixopen::the_default_host_matches_windows)
    pub fn unloaded<D: DllState>(&mut self, ctx: &Ctx<'_, '_, D>, stem: &str) -> Result<(), End> {
        match Dll::named(stem).and_then(|dll| ctx.core().leaves.get(dll)).and_then(|leaf| leaf.hooks.unloaded) {
            Some(unloaded) => unloaded(self.0, ctx.process()),
            None => Ok(()),
        }
    }

    /// ExitProcess ([`Windows::exit_process`])。
    pub(in crate::win) fn exit_process(&mut self, (win, env): (&mut Windows, &mut Env<'_>), thread: ThreadId, code: u32) -> Result<Reply, End> {
        win.exit_process(self.0, env, thread, code)
    }

    /// ExitThread ([`Windows::end_thread`])。
    pub(in crate::win) fn end_thread(&mut self, (win, env): (&mut Windows, &mut Env<'_>), thread: ThreadId, code: u32) -> Result<Reply, End> {
        win.end_thread(self.0, env, thread, code)
    }
}

/// 終端したファイル全体の読み込み。
#[derive(Clone, Copy, Debug)]
pub struct Finished<'a> {
    /// 要求の番号。
    pub io: IoId,
    /// 読んだファイル。
    pub file: FileKey,
    /// 終端の仕方。
    pub outcome: IoOutcome,
    /// 読んだ中身。
    pub data: &'a [u8],
}

/// 読み終えた後の答えを決める関数。
type Settled = fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), At, Finished<'_>) -> Result<Answered, End>;

/// 待ちが解けた後の続き。`None` なら [`Reads::settled`] の決めた答えを返す。
type Resumed = fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), At, IoId) -> Result<Option<Reply>, End>;

/// [`super::Whole::Leaf`] で出した読み込みの続き。
#[derive(Clone, Copy, Debug)]
pub struct Reads {
    /// 読み終えた後の答えを決める。
    pub settled: Settled,
    /// 待ちが解けた後も処理を続ける DLL の続き。
    pub resumed: Option<Resumed>,
    /// 待っていたスレッドが終わった読み込みを忘れる。
    pub forget: fn(&mut Loans<'_>, &mut Windows, IoId) -> Result<(), End>,
}

/// 自分の DLL の表 `tables` の、呼ばれた関数 `name` の行。続きの状態は、断るときに名乗る関数を、この行で覚える (保存は行の名前で書く)。
///
/// # 契約
/// - 拒む: 表に無ければ内部の不変条件の違反
/// - 後: その名前の行
pub fn called(tables: &'static [&'static [Api]], name: &str) -> Result<&'static Api, End> {
    tables.iter().find_map(|apis| apis.iter().find(|spec| spec.name == name)).ok_or(state("呼ばれた関数の行が無い"))
}

/// 葉の DLL `D` の処理の文脈を、`loans` の状態を借りて作る。
pub fn enter<'w, 'e, D: DllState>(loans: &'w mut Loans<'_>, (win, env): (&'w mut Windows, &'w mut Env<'e>), at: At) -> Result<Ctx<'w, 'e, D>, End> {
    let lent = D::lend(loans, win.core.process).ok_or(state("状態を渡されていない葉の DLL"))?;
    Ok(Ctx::lent(win, lent, env, at))
}
