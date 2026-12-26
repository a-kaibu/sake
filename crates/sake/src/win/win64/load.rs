//! PE32+ のイメージをプロセスに置き、最初のスレッドを x64 の形で始める。

use crate::win::api::Dll;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use super::apis::Wide;
use super::unwinder::Primitive;
use crate::end::{End, Unsupported};
use crate::pe::{Export, Image, Import, Symbol};
use crate::win::flat::First;
use crate::win::handles::Object;
use crate::win::exports::{Exported, by_ordinal};
use crate::win::kernel32::library::{module_file, module_stem};
use crate::win::modules::file_name;
use crate::win::{Env, GateTarget, Windows, peb, state, userland};

/// 置いた x64 の kernelbase.dll の、".dll" を外した名前。
const KERNELBASE: &str = "kernelbase";
/// 置く x64 の msvcrt.dll の名前。
pub(in crate::win) const MSVCRT: &str = "msvcrt.dll";

impl Windows {
    /// x64 のイメージの import の入口。
    ///
    /// # 契約
    /// - 拒む: 実行ファイルと同じ所の DLL の import か、入口が尽きれば `End`
    /// - 後: ゲストの中で動く関数ならその番地。他は表 ([`Wide`]) の関数の入口。表に無い関数は、呼ばれるまで止めない @test(sake::win64 what_is_not_listed_is_named)
    /// - 変える: self
    /// - 失敗: 変えうる self — 新しい入口を足した後で範囲を超えると分かる
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (結ぶだけ)
    #[flux_rs::spec(fn(&mut Self, &Import) -> Result<u32, End>)]
    pub(in crate::win) fn bind64(&mut self, import: &Import) -> Result<u32, End> {
        let module = import.module.as_ref().to_owned();
        // 序数の import は、Windows の DLL のその序数の名前で表を引く。
        let symbol = match &import.symbol {
            Symbol::Name(name) => name.clone(),
            Symbol::Ordinal(ordinal) => match by_ordinal(module_stem(&file_name(&module)), *ordinal) {
                Some(Exported::Named(name)) => name.to_owned(),
                Some(Exported::Nameless) => crate::win::api::nameless_or_number(module_stem(&file_name(&module)), *ordinal),
                Some(Exported::Absent) | None => format!("#{ordinal}"),
            },
        };
        if let Some(entry) = self.wide_userland(&module, &import.symbol)? {
            return Ok(entry);
        }
        // 読み込んだ x64 の DLL (msvcrt.dll と実行ファイルと同じ所の DLL) に在る名前はその関数。無い名前は、呼ばれたら止まる入口。
        if self.core.modules.iter().any(|loaded| loaded.wide && loaded.name == file_name(&module)) {
            return match self.find_export(&module, &import.symbol)? {
                Some(address) => Ok(address),
                None => self.wide_gate(module, symbol),
            };
        }
        if self.beside_exe(&module) {
            return Err(End::Unsupported(Unsupported::Import { module, symbol }));
        }
        // import した DLL は読み込まれている (32 ビットの [`Windows::bind`] と同じ)。
        self.imported_table(crate::win::kernel32::dynamic::apiset_host(&module).absent(Absent::NotFound, &module));
        self.wide_gate(module, symbol)
    }

    /// 互換層の関数 `symbol` (DLL は `module`) を x64 から呼ぶ入口。
    ///
    /// # 契約
    /// - 拒む: 入口が尽きれば `End`
    /// - 後: 表 ([`Wide`]) の関数か、両方の幅の引数を受ける関数の入口。どちらでもなければ、呼ばれたら止まる入口 @test(sake::win64 what_is_not_listed_is_named)
    /// - 変える: self
    /// - 失敗: 変えうる self — 新しい入口を足した後で範囲を超えると分かる
    fn wide_gate(&mut self, module: String, symbol: String) -> Result<u32, End> {
        let target = if let Some(primitive) = Primitive::find(&module, &symbol) {
            GateTarget::Unwinder(primitive)
        } else if let Some(wide) = Wide::find(&module, &symbol) {
            GateTarget::Wide(Box::new(wide))
        } else if let Some(api) = Dll::named(&module).and_then(|dll| self.core.leaves.find(dll, &symbol)).filter(|api| api.portable) {
            GateTarget::PortableImport(api)
        } else {
            GateTarget::Missing { module, symbol }
        };
        self.gate_address(target).ok_or(End::Unsupported(Unsupported::TooManyImports))
    }

    /// システムの DLL `module` (".dll" を外した小文字) の関数 `name` を x64 から呼ぶ番地。
    ///
    /// # 契約
    /// - 前: `name` は x64 の `module` が export する @caller
    /// - 拒む: 入口が尽きれば `End`
    /// - 後: ゲストの中で動く関数ならその番地、他は [`Windows::wide_gate`] の入口。kernelbase の関数は、kernel32 の同じ名前の関数 @test(sake::guests x64proc::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 新しい入口を足した後で範囲を超えると分かる
    pub(in crate::win) fn wide_entry(&mut self, module: &str, name: &str) -> Result<u32, End> {
        match self.wide_userland(module, &Symbol::Name(name.to_owned()))? {
            Some(entry) => Ok(entry),
            None => self.wide_gate(module_file(if module == KERNELBASE { "kernel32" } else { module }), name.to_owned()),
        }
    }

    /// `module` の `symbol` がゲストの中で動く x64 の関数なら、その番地。`module` は import の書いたままか、[`KERNELBASE`]。
    ///
    /// # 契約
    /// - 拒む: export が別の DLL へ送るなら `End`
    /// - 後: 置いた x64 の kernelbase.dll の同じ名前の export の番地。無ければ `None` @test(sake::guests x64locks::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (置いた所による)
    fn wide_userland(&self, module: &str, symbol: &Symbol) -> Result<Option<u32>, End> {
        let (Some((base, exports)), Symbol::Name(name), true) = (&self.win64.userland, symbol, module == KERNELBASE || userland::in_guest_wide(module, symbol)) else { return Ok(None) };
        match exports.by_name(name) {
            Some(Export::Code(rva)) => Ok(Some(base.wrapping_add(*rva))),
            Some(Export::Forward(_)) => Err(state("転送する x64 の kernelbase.dll")),
            None => Ok(None),
        }
    }

    /// ユーザーモードだけで済む関数の x64 の DLL を置く。
    ///
    /// # 契約
    /// - 拒む: DLL を読めないか、置けなければ `End`
    /// - 後: 後から結ぶ import は、その DLL の関数に結ぶ @test(sake::guests x64locks::the_default_host_matches_windows)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 途中まで置いて止まる
    fn place_userland(&mut self, env: &mut Env<'_>) -> Result<(), End> {
        let mut image = crate::pe::parse_dll::<u64>(sake_crt::KERNELBASE64).map_err(End::BadImage)?;
        let exports = core::mem::take(&mut image.exports);
        let base = self.place_image(env, image, Self::bind64)?.base;
        self.win64.userland = Some((base.get(), exports));
        Ok(())
    }

    /// 動いているプロセス (核だけのもの) に x64 のイメージ `image` を置き、最初のスレッドを実行待ちにする。
    ///
    /// # 契約
    /// - 拒む: 入口の無いイメージ、資源が尽きるか kome の失敗なら `End`
    /// - 後: 32 ビットと 64 ビットの両方の環境を置き、最初のスレッドを実行待ちにする。スレッドは 32 ビットの初めの仕事の後で x64 の入口から走る @test(sake::guests x64call::the_default_host_matches_windows)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 途中まで置いて止まる (後片付けは実行統括がプロセスごと行う)
    ///
    /// 篩型で絞らない: コマンド行はどの長さでも (ゲストへ写すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, Image<u64>, String, &[u16], Object) -> Result<(), End>)]
    pub(in crate::win) fn load_wide(&mut self, env: &mut Env<'_>, image: Image<u64>, exe_path: String, command: &[u16], input: Object) -> Result<(), End> {
        let entry = image.entry.ok_or(End::Unsupported(Unsupported::NoEntry))?;
        let version = image.subsystem_version;
        self.win64.tasks = Some(BTreeMap::new());
        self.place_userland(env)?;
        for needed in self.beside_exe_imports(&image.imports) {
            self.load_library(env, &needed, &mut Vec::new())?;
        }
        let (base, tls) = self.place_executable(env, image, &[], Self::bind64)?;
        let narrow = self.place_environment(env, version, base, exe_path, command, crate::win::launch::Streams::Fresh(input))?;
        let environment = self.system_page(env)?.map_err(End::Limit)?;
        peb::fill(self.core.process, env, peb::WIDE, environment, base, self.own.kernel32.std_handles)?;
        self.win64.environment = Some(environment);
        self.win64.tls = tls;

        let First { thread, id, stack, esp } = self.first_flat(env, GateTarget::WideReturn, narrow)?;
        let room = self.wide_room(env, stack)?.map_err(End::Limit)?;
        self.furnish(env, (thread, id, esp), room, (base.wrapping_add(entry), environment))?;
        Ok(())
    }
}
