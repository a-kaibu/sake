//! D3DCompile の中身: 高水準シェーダー言語の構文と型を調べる。

mod call;
mod class;
mod declare;
mod expression;
mod fold;
mod function;
mod intrinsic;
mod kinds;
mod lower;
mod method;
mod numbers;
mod operate;
mod options;
mod overload;
mod reader;
mod register;
mod scope;
mod shapes;
mod specifier;
mod statement;
mod structure;
mod table;
mod technique;
mod tree;
mod unit;
mod usage;
mod words;

use sake_shader::preprocess::{Place, State};
use self::reader::{Cut, Halt, SourceReader};
use self::scope::Scopes;
pub use self::options::{Entry, Halted, Order, compile, is_library, passes};
pub use self::tree::Program;

/// Windows の答えの決まらないソースと引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 前処理の答えが決まらない。
    Preprocess(sake_shader::preprocess::Refusal),
    /// シェーダーの組み立ての言葉 (asm { … }) を含むソースの翻訳
    ShaderAssembly,
    /// 測っていない対象への翻訳 (ps と vs の 4_0・4_1・5_0 の他)
    ShaderTarget,
    /// D3DCompile の測っていない旗
    ShaderFlags,
    /// テクスチャや標本の取り方を、構造体・並び・変わる番号で受け渡すソースの翻訳
    ResourceValue,
    /// 書き込める物 (UAV) を使うソースの翻訳
    ResourceWrite,
    /// 外から値を決める変数を書き換えるソースの翻訳
    ConstantWrite,
    /// テクスチャを読んだ状態か、詳しさの下限を渡すソースの翻訳
    TextureStatus,
    /// 測っていないテクスチャのメソッドを使うソースの翻訳
    TextureMethod,
    /// tbuffer を使うソースの翻訳
    TextureBuffer,
    /// groupshared の変数を使うソースの翻訳
    GroupShared,
    /// レジスタか容器の大きさの上限を超えるソースの翻訳
    ManyRegisters,
    /// 32 ビットに収まらない番号を、意味の名前かレジスタに付けたソースの翻訳
    LargeNumber,
    /// 値の置き場所を決められなかったソースの翻訳
    LostValue,
    /// 倍精度の小数か、精度の下限だけを決めた数を使うソースの翻訳
    SmallOrLargeNumber,
    /// 根の署名を書いたソースの翻訳
    RootSignature,
    /// clipplanes を付けた関数の翻訳
    ClipPlanes,
    /// 測っていない組み込み関数を使うソースの翻訳
    ShaderIntrinsic,
    /// 標本の位置で読み直す関数を、画素でない対象で使うソースの翻訳
    VertexSample,
}

/// 式。誤りがあって型が決まらなければ無い。
type Maybe = Option<tree::Expr>;

/// 構文と型を調べる途中の状態。
#[derive(Debug)]
pub(crate) struct Compiler {
    read: SourceReader,
    /// 意味の誤りを書いた。今の文を読み終えたら翻訳を終える。
    failed: bool,
    /// 誤りを書いたか、値の決まらない所があった。
    broken: bool,
    scopes: Scopes,
    /// 組み立てたプログラム。
    program: Program,
    /// 宣言した構造体の数。
    structs: usize,
    /// 今の関数の番号。
    within: Option<usize>,
    /// 今の `cbuffer` の番号。
    block: Option<usize>,
    /// 状態の値を読んでいる。知らない名前は状態の値の名前になる。
    stating: bool,
    /// 今の式を読み終えた時に、次の字句をもう見ていたか。見ていれば、誤りの後もその字句だけは読む。
    seen: usize,
    /// 構文と型に誤りの無い時だけ書く誤り。
    late: Vec<(Place, &'static str, String)>,
    /// 置き場所の書き方の誤り。構文と型に誤りが無ければ、読み終えてから全部書く。
    homes: Vec<(Place, &'static str, String)>,
    /// 今の名前空間の頭。
    prefix: Vec<u8>,
    /// 対象の名前。
    profile: String,
    /// 古い書き方を読む。
    old: bool,
}

impl Compiler {
    /// `state` のソースを調べ始める。
    ///
    /// # 契約
    /// - 後: `state` のソースを調べ始める @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(State, &str, bool) -> Self)]
    fn new(state: State, profile: &str, old: bool) -> Self {
        Self {
            read: SourceReader::new(state),
            failed: false,
            broken: false,
            scopes: Scopes::default(),
            program: Program::default(),
            structs: 0,
            within: None,
            block: None,
            stating: false,
            late: Vec::new(),
            homes: Vec::new(),
            seen: 1,
            prefix: Vec::new(),
            profile: profile.to_owned(),
            old,
        }
    }

    /// 意味の誤りを書く。
    ///
    /// # 契約
    /// - 後: 意味の誤りを書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Place, &str, &[&[u8]]) -> ())]
    fn wrong(&mut self, place: Place, code: &str, text: &[&[u8]]) {
        self.failed = true;
        self.broken = true;
        self.read.close(self.seen);
        self.read.state.report(place, &format!("error {code}"), text);
    }

    /// 構文と型に誤りが無ければ、読み終えてから書く誤り。
    ///
    /// # 契約
    /// - 後: 構文と型に誤りが無ければ、読み終えてから書く誤り @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Place, &str, String) -> ())]
    fn later(&mut self, place: Place, code: &'static str, text: String) {
        self.late.push((place, code, text));
    }

    /// 置き場所の書き方の誤りを、後で書くように残す。
    ///
    /// # 契約
    /// - 後: 置き場所の書き方の誤りを、後で書くように残す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Place, &str, String) -> ())]
    fn homeless(&mut self, place: Place, code: &'static str, text: String) {
        self.homes.push((place, code, text));
    }

    /// 警告を書く。
    ///
    /// # 契約
    /// - 後: 警告を書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Place, &str, &[&[u8]]) -> ())]
    fn warn(&mut self, place: Place, code: &str, text: &[&[u8]]) {
        if self.failed {
            return;
        }
        self.read.state.report(place, &format!("warning {code}"), text);
    }

    /// 次の字句を見ずに決まる式を作る。
    ///
    /// # 契約
    /// - 後: 次の字句を見ずに決まる式を作る @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, _) -> T)]
    fn unseen<T>(&mut self, body: impl FnOnce(&mut Self) -> T) -> T {
        self.seen = 0;
        let made = body(self);
        self.seen = 1;
        made
    }

    /// 次の字句が思わぬものだと書く。
    ///
    /// # 契約
    /// - 後: 次の字句が思わぬものだと書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Halt)]
    fn unexpected(&mut self) -> Halt {
        if self.failed {
            return Halt::End;
        }
        self.broken = true;
        match self.read.unexpected() {
            Ok(halt) | Err(halt) => halt,
        }
    }

    /// 意味の誤りがあれば翻訳を終える。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 意味の誤りがあれば翻訳を終える @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self) -> Result<(), Halt>)]
    const fn settle(&self) -> Result<(), Halt> {
        if self.failed { Err(Halt::End) } else { Ok(()) }
    }

    /// `text` を取る。違えば文法の誤り。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `text` を取る。違えば文法の誤り @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<sake_shader::preprocess::Token, Halt>)]
    fn expect(&mut self, text: &[u8]) -> Result<sake_shader::preprocess::Token, Halt> {
        if self.read.at(text)? { self.read.read_on() } else { Err(self.unexpected()) }
    }
}

/// 状態 `state` のソースを、対象 `profile` のために調べる。`old` なら古い書き方も読む。答えは、使えるプログラムか、前処理を続けられない訳と、誤りの文を持つ状態。
///
/// # 契約
/// - 後: 状態 `state` のソースを、対象 `profile` のために調べる。`old` なら古い書き方も読む。答えは、使えるプログラムか、前処理を続けられない訳と、誤りの文を持つ状態 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(State, &str, bool) -> (Result<Option<Program>, Cut>, State))]
fn check(state: State, profile: &str, old: bool) -> (Result<Option<Program>, Cut>, State) {
    let mut compiler = Compiler::new(state, profile, old);
    match compiler.unit() {
        Ok(()) if compiler.broken => {}
        Ok(()) => {
            let homes = core::mem::take(&mut compiler.homes);
            let count = homes.len().max(1);
            for (place, code, text) in homes.into_iter().chain(core::mem::take(&mut compiler.late)).take(count) {
                compiler.wrong(place, code, &[text.as_bytes()]);
            }
        }
        Err(Halt::Syntax | Halt::End) => compiler.broken = true,
        Err(Halt::Cut(stop)) => return (Err(stop), compiler.read.state),
    }
    if compiler.broken
        && let Err(Halt::Cut(stop)) = compiler.read.drain()
    {
        return (Err(stop), compiler.read.state);
    }
    let program = (!compiler.broken).then_some(compiler.program);
    (Ok(program), compiler.read.state)
}

#[cfg(test)]
mod tests;
