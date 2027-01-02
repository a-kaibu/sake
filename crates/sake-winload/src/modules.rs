//! プロセスが読み込んだゲストの DLL の並びと、その数え方。欄を変えるのはこの module の操作だけ。

use core::ops::Deref;

use sake_core::end::Broken;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::ledger::present::STAYS;
use sake_save::Save;
use sake_winapi::args::Hinstance;
use sake_winapi::step::Halt;

pub mod leaving;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use leaving::{Leaving, leaving};

/// 置いた DLL。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Placed {
    /// ファイルの名前 (小文字、拡張子つき)。
    pub name: String,
    /// ゲストから見えるパス (大文字と小文字は元のまま)。
    pub path: String,
    /// 置いた基底。
    pub base: u32,
    /// 初期化の関数のアドレス。無ければ `None`。
    pub entry: Option<u32>,
    /// import するゲストの DLL の名前。
    pub needs: Vec<String>,
    /// x64 のコードの DLL (初期化の関数も x64 で呼ぶ)。
    pub wide: bool,
}

/// 読み込んだ DLL。`I` は置いた像の、読み込みの決まりに要らないもの (export・資源など)。
#[derive(Debug, Save)]
pub struct Module<I> {
    /// 置いた DLL。
    placed: Placed,
    /// 像。
    pub image: I,
    /// スレッドの初めと終わり (DLL_THREAD_ATTACH・DLL_THREAD_DETACH) を初期化の関数に知らせる
    /// (`DisableThreadLibraryCalls` で知らせなくなる)。
    thread_calls: bool,
    /// 置いた順の番号 (1 から。0 はまだつけていない。スレッドの初めの知らせは、初期化の順でなくこの順)。
    number: u32,
    /// 起動のときに読み込んだか、プロセスの終わりまで放さない DLL。
    pinned: bool,
    /// 実行中に読み込んだ数から `FreeLibrary` で放した数を引いた数。
    loads: u32,
    /// 実行中の読み込みで新しく読み込んだものとした表の DLL の名前 (外すときに数を戻す)。
    tables: Vec<String>,
}

impl<I> Deref for Module<I> {
    type Target = Placed;

    fn deref(&self) -> &Placed {
        &self.placed
    }
}

impl<I> Module<I> {
    /// スレッドの初めと終わりを初期化の関数に知らせるか。
    #[must_use]
    pub const fn thread_calls(&self) -> bool {
        self.thread_calls
    }

    /// 置いた順の番号。
    #[must_use]
    pub const fn number(&self) -> u32 {
        self.number
    }

    /// Windows の答える参照の数。
    ///
    /// # 契約
    /// - 後: 放さない DLL は [`STAYS`]、他は読み込んだ数 @test(any_loads_and_frees_keep_the_counted_modules)
    #[must_use]
    pub const fn usage(&self) -> u32 {
        if self.pinned { STAYS } else { self.loads }
    }

    /// 新しく読み込んだものとした表の DLL の名前。
    #[must_use]
    pub fn tables(&self) -> &[String] {
        &self.tables
    }

    /// 読み込みだけで残る DLL (他の DLL の import でなく)。
    const fn root(&self) -> bool {
        self.pinned || self.loads != 0
    }
}

/// 見つけたモジュールの読み込んだ数の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counting {
    /// 一つ増やす。
    Added,
    /// プロセスの終わりまで放さない (GET_MODULE_HANDLE_EX_FLAG_PIN)。
    Pinned,
    /// 変えない (GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT)。
    Unchanged,
}

/// 数え方 `counting` の後の (読み込んだ数, 放しても外れないか)。
///
/// # 契約
/// - 拒む: 数があふれれば `None`
/// - 後: [`Counting::Added`] は外れない DLL の他の数を一つ増やし、[`Counting::Pinned`] は外れない印を付け、[`Counting::Unchanged`] は何も変えない @kani(plug_counts)
const fn counted(loads: u32, pinned: bool, counting: Counting) -> Option<(u32, bool)> {
    match (counting, pinned) {
        (Counting::Unchanged, _) | (Counting::Added, true) => Some((loads, pinned)),
        (Counting::Pinned, _) => Some((loads, true)),
        (Counting::Added, false) => match loads.checked_add(1) {
            Some(loads) => Some((loads, false)),
            None => None,
        },
    }
}

/// 読み込んだ DLL の並び (初期化の順)。
#[derive(Debug, Save)]
pub struct Modules<I>(Vec<Module<I>>);

impl<I> Default for Modules<I> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<I> Deref for Modules<I> {
    type Target = [Module<I>];

    fn deref(&self) -> &[Module<I>] {
        &self.0
    }
}

/// 並びに無い DLL の障害。
const fn missing() -> Halt {
    Halt::Broken(Broken::State("読み込んだ DLL が無い"))
}

impl<I> Modules<I> {
    /// 名前 `name` (小文字、拡張子つき) の DLL。
    #[must_use]
    pub fn named(&self, name: &str) -> Option<&Module<I>> {
        self.iter().find(|module| module.name == name)
    }

    /// 基底 `base` の DLL。
    #[must_use]
    pub fn based(&self, base: Hinstance) -> Option<&Module<I>> {
        self.iter().find(|module| module.base == base.0)
    }

    /// 基底 `base` の DLL を変える。
    fn change(&mut self, base: Hinstance) -> Result<&mut Module<I>, Halt> {
        self.0.iter_mut().find(|module| module.base == base.0).ok_or(missing())
    }

    /// 置いた DLL `placed` を、放さない DLL として並びの終わりに加える ([`Modules::brought`] が放せる DLL を決める)。
    ///
    /// # 契約
    /// - 後: 並びの終わりにあり、スレッドの知らせを受け、番号は無い @test(any_loads_and_frees_keep_the_counted_modules)
    pub fn add(&mut self, placed: Placed, image: I) {
        self.0.push(Module { placed, image, thread_calls: true, number: 0, pinned: true, loads: 0, tables: Vec::new() });
    }

    /// 名前 `name` の DLL を並びから外して返す。
    ///
    /// # 契約
    /// - 後: その DLL だけが無くなる @test(any_loads_and_frees_keep_the_counted_modules)
    pub fn remove(&mut self, name: &str) -> Option<Module<I>> {
        let index = self.iter().position(|module| module.name == name)?;
        Some(self.0.remove(index))
    }

    /// 番号のまだ無い DLL に、置いた順の番号をつける。Windows は `roots` を順に置き、その後、置いた順に
    /// それぞれの import する DLL を置く (幅優先。Windows は import する DLL のファイルを並べて読み、並べた DLL どうしの順は動かすたびに変わる)。
    ///
    /// # 契約
    /// - 拒む: 番号があふれれば内部の障害
    /// - 後: 新しい DLL の番号は前からの DLL の番号より大きく、`roots` から幅優先の順 @test(new_modules_are_numbered_breadth_first) @test(sake::guests loadplug::the_default_host_matches_windows) @test(sake::guests tls::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 上の拒むもの。
    pub fn number_from(&mut self, roots: Vec<String>) -> Result<(), Halt> {
        let mut last = 0;
        for module in &self.0 {
            if module.number > last {
                last = module.number;
            }
        }
        let mut open = roots;
        let mut at = 0;
        while let Some(name) = open.get(at).cloned() {
            at = at.saturating_add(1);
            if let Some(module) = self.0.iter_mut().find(|module| module.number == 0 && module.placed.name == name) {
                last = last.checked_add(1).ok_or(Halt::Broken(Broken::State("DLL を置いた順の番号があふれた")))?;
                module.number = last;
                open.extend_from_slice(&module.placed.needs);
            }
        }
        Ok(())
    }

    /// 並びの `first` 番目から後を、`root` の実行中の読み込みで来た DLL とする。`tables` は一緒に読み込んだ表の DLL、`stays` は放さない DLL の名前。
    ///
    /// # 契約
    /// - 後: `stays` の DLL の他は放せる DLL で、`root` の読み込んだ数は 1。答えはその DLL の名前 (初期化の順) @test(any_loads_and_frees_keep_the_counted_modules)
    pub fn brought(&mut self, first: usize, root: &str, tables: &[String], stays: fn(&str) -> bool) -> Vec<String> {
        let mut names = Vec::new();
        for module in self.0.iter_mut().skip(first) {
            module.pinned = stays(&module.placed.name);
            if module.placed.name == root {
                module.loads = 1;
                module.tables = tables.to_vec();
            }
            names.push(module.placed.name.clone());
        }
        names
    }

    /// 名前 `name` の DLL を COM が持つので、放さないようにする。今読み込んだのなら `path` がそのパスになり、答えは一緒に読み込んだ表の DLL。
    ///
    /// # 契約
    /// - 拒む: 並びに無ければ `None`
    /// - 後: 放しても外れない @test(any_loads_and_frees_keep_the_counted_modules)
    pub fn adopt(&mut self, name: &str, path: Option<String>) -> Option<Vec<String>> {
        let module = self.0.iter_mut().find(|module| module.placed.name == name)?;
        module.pinned = true;
        let Some(path) = path else { return Some(Vec::new()) };
        module.placed.path = path;
        Some(core::mem::take(&mut module.tables))
    }

    /// 基底 `base` の DLL にスレッドの初めと終わりを知らせなくする。
    ///
    /// # Errors
    ///
    /// 並びに無い内部の障害。
    pub fn silence(&mut self, base: Hinstance) -> Result<(), Halt> {
        self.change(base)?.thread_calls = false;
        Ok(())
    }

    /// 基底 `base` の DLL を `counting` のとおり数える。
    ///
    /// # 契約
    /// - 拒む: 数があふれる
    /// - 後: [`counted`] の数と印 @test(any_loads_and_frees_keep_the_counted_modules) @test(sake::guests modex::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 上の拒むものと、並びに無い内部の障害。
    pub fn count(&mut self, base: Hinstance, counting: Counting) -> Result<(), Halt> {
        let module = self.change(base)?;
        let Some((loads, pinned)) = counted(module.loads, module.pinned, counting) else { return Err(Halt::Refused(Kernel32Case::LoadCountOverflow.into())) };
        module.loads = loads;
        module.pinned = pinned;
        Ok(())
    }

    /// 基底 `base` の DLL の数を一つ減らし、着かなくなって外れる DLL を返す。
    ///
    /// # 契約
    /// - 拒む: [`leaving`] の拒むもの
    /// - 後: 外れない DLL と数が 0 の DLL は変えない @test(any_loads_and_frees_keep_the_counted_modules) @test(sake::guests loadplug::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 数を減らした後で止まる
    ///
    /// # Errors
    ///
    /// 上の拒むものと、並びに無い内部の障害。
    pub fn release(&mut self, base: Hinstance) -> Result<Leaving, Halt> {
        let module = self.change(base)?;
        if module.pinned || module.loads == 0 {
            return Ok(Leaving::default());
        }
        module.loads = module.loads.saturating_sub(1);
        let first = self.iter().position(|module| module.base == base.0).ok_or(missing())?;
        leaving(self, first)
    }
}
