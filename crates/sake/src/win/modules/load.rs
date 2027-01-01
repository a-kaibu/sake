//! DLL を探して読み、番号を付ける。

use sake_kernel32_core::ledger::names::module_stem;

use super::*;

impl Windows {
    /// `module` をゲストの DLL として読むか: sake の C のランタイム ([`sake_crt::RUNTIMES`]) か、
    /// 実行ファイルと同じ所の DLL (KnownDLLs と、同じ所に無い DLL は互換層の関数の表)。
    #[must_use]
    pub fn known_dll(name: &str) -> bool {
        KNOWN_DLLS.contains(&name) && runtime(name).is_none()
    }

    /// 名前 (拡張子つき、大文字と小文字を区別しない) の DLL が Windows 実機のシステムのディレクトリに無いなら、その証。
    ///
    /// # 契約
    /// - 拒む: [`SYSTEM_DLLS`] か [`SYSTEM_MODULES`] の行にある名前 (Windows では読める DLL) と、一覧を測っていない拡張子の名前は `None`
    /// - 後: 拡張子が無いか [`LISTED_EXTENSIONS`] で、どちらの行にも無い名前だけ証を返す @test(system_dlls_are_the_measured_sorted_names) @test(system_modules_cover_the_measured_extensions)
    #[must_use]
    pub fn absent_dll(name: &str) -> Option<AbsentDll> {
        let listed = name.rsplit_once('.').is_none_or(|(_, extension)| LISTED_EXTENSIONS.iter().any(|listed| listed.eq_ignore_ascii_case(extension)));
        (listed && !Self::present_dll(name)).then_some(AbsentDll(()))
    }

    /// 名前 (大文字と小文字を区別しない、拡張子つき) の DLL が Windows 実機のシステムのディレクトリに在ると測ったか。
    ///
    /// # 契約
    /// - 後: [`SYSTEM_DLLS`] か [`SYSTEM_MODULES`] の行にある名前だけ真 (一覧を測っていない拡張子の名前は偽) @test(system_dlls_are_the_measured_sorted_names) @test(system_modules_cover_the_measured_extensions)
    #[must_use]
    pub fn present_dll(name: &str) -> bool {
        SYSTEM_DLLS.lines().chain(SYSTEM_MODULES.lines()).any(|line| line.eq_ignore_ascii_case(name))
    }

    /// ゲストの DLL (C のランタイムか、KnownDLLs でない名前) で、中身があるか既に読み込んだか。
    pub(in crate::win) fn beside_exe(&self, module: &str) -> bool {
        let name = file_name(module);
        let guest = runtime(&name).is_some() || !KNOWN_DLLS.contains(&name.as_ref());
        guest && (self.core.libraries.contains_key(name.as_ref()) || self.core.modules.iter().any(|loaded| loaded.name == name))
    }

    /// import `imports` のうち、実行ファイルと同じ所の DLL の名前 (重ならず、現れた順)。
    ///
    /// # 契約
    /// - 後: [`Windows::beside_exe`] の DLL の import のモジュールの名前を、重ならないように現れた順に @test(sake::dll dll::the_default_host_matches_windows)
    pub(in crate::win) fn beside_exe_imports(&self, imports: &[crate::pe::Import]) -> Vec<String> {
        let mut needed: Vec<String> = Vec::new();
        for import in imports {
            if self.beside_exe(&import.module) && !needed.iter().any(|known| **known == *import.module) {
                needed.push(import.module.as_ref().to_owned());
            }
        }
        needed
    }

    /// `module` (実行ファイルと同じ所の DLL) と、その依存を読み込む。`chain` は読み込みの途中の DLL。x64 のプロセスは PE32+ の DLL と、x64 の C のランタイムを読み込む。
    ///
    /// # 契約
    /// - 拒む: 依存が輪になるか、プロセスの幅でない・扱わない DLL か、置けなければ `End`
    /// - 後: 読み込んでいなければ、依存の後に読み込んだ DLL の一覧に並べる @test(sake::dll dll::the_default_host_matches_windows) @test(sake::guests x64load::the_default_host_matches_windows)
    /// - 失敗: 変えうる self, env — 途中まで置いて止まる
    pub(in crate::win) fn load_library(&mut self, env: &mut Env<'_>, module: &str, chain: &mut Vec<String>) -> Result<(), End> {
        let name = file_name(module);
        if self.core.modules.iter().any(|loaded| loaded.name == name) {
            return Ok(());
        }
        let name = name.into_owned();
        // x64 のプロセスでも、sake の C のランタイムの他の DLL (kernelbase.dll など) は隠れた 32 ビットの側が使う 32 ビットの版。
        // msvcrt.dll と実行ファイルと同じ所の DLL は、プログラムの使う x64 の版を読む。
        if self.is_wide() && name == super::super::win64::MSVCRT {
            return self.load_wide_runtime(env, &name, sake_crt::MSVCRT64, Self::bind64);
        }
        if self.is_wide() && self.core.libraries.get(&name).is_some_and(|library| matches!(library.bytes, Contents::Beside(_))) {
            return self.load_library_as::<u64>(env, name, chain, Self::bind64);
        }
        self.load_library_as::<u32>(env, name, chain, Self::bind)
    }

    /// 番地の幅が `A` の DLL `name` を読み込む ([`Windows::load_library`])。
    fn load_library_as<A: crate::pe::Width>(&mut self, env: &mut Env<'_>, name: String, chain: &mut Vec<String>, bind: fn(&mut Windows, &Import) -> Result<u32, End>) -> Result<(), End> {
        if chain.contains(&name) {
            return Err(End::Unsupported(Unsupported::ImportCycle(name)));
        }
        let library = self.core.libraries.get(&name).ok_or(state("読み込む DLL の中身が無い"))?;
        if matches!(library.bytes, Contents::Runtime(_)) && self.own.kernel32.ledger.page(module_stem(&name)).is_some() {
            return Err(api::unsupported("LoadLibraryA", crate::win::cases::Kernel32Case::RuntimeAfterHandle));
        }
        let image = match crate::pe::parse_dll::<A>(library.bytes.bytes()) {
            Ok(image) => image,
            Err(crate::pe::PeError::Unsupported(feature)) => return Err(End::Unsupported(Unsupported::Image(feature))),
            Err(error @ (crate::pe::PeError::Truncated(_) | crate::pe::PeError::Malformed(_))) => return Err(End::BadImage(error)),
        };
        if image.tls.is_some() {
            return Err(End::Unsupported(Unsupported::DllTls(name)));
        }
        let path = library.path.clone();
        chain.push(name.clone());
        let needed = self.beside_exe_imports(&image.imports);
        for dependency in &needed {
            self.load_library(env, dependency, chain)?;
        }
        chain.pop();
        let before = table_runtime(&name).then(|| self.own.kernel32.ledger.imported());
        let module = self.place_module(env, image, bind, name.clone(), path)?;
        if let Some(before) = before {
            // sake の DLL が何を import するかは Windows の DLL と違う。Windows で一緒に読み込まれる DLL は、名前から決まる ([`sake_kernel32_core::ledger::closures::closure`])。
            let own = self.own.kernel32.ledger.release_imports(&before);
            self.own.kernel32.ledger.drop_loads(&own);
            self.imported_table(&name);
        }
        self.core.modules.push(Module { needs: needed, ..module });
        Ok(())
    }

    /// `image` を置き、読み込んだ DLL の一覧に並べる形にする (import する DLL は無し)。x64 かはイメージの番地の幅。
    ///
    /// # 契約
    /// - 拒む: 置けなければ `End`
    /// - 後: 置いた番地と大きさ、入口、export を持つ @test(sake::dll dll::the_default_host_matches_windows) @test(sake::guests x64crt::the_default_host_matches_windows)
    /// - 失敗: 変えうる self, env — 途中まで置いて止まる
    fn place_module<A: crate::pe::Width>(&mut self, env: &mut Env<'_>, mut image: crate::pe::Image<A>, bind: fn(&mut Windows, &Import) -> Result<u32, End>, name: String, path: String) -> Result<Module, End> {
        let exports = core::mem::take(&mut image.exports);
        let handlers = core::mem::take(&mut image.handlers);
        let resources = crate::win::resources::ModuleResources::hold_resources(core::mem::take(&mut image.resources));
        let (entry, size) = (image.entry, image.size());
        let base = self.place_image(env, image, bind)?.base;
        let entry = entry.map(|rva| At { base: base.get(), offset: rva }.address());
        Ok(Module { name, path, base: base.get(), size, entry, exports, resources, handlers, thread_calls: true, placed: 0, pinned: true, loads: 0, needs: Vec::new(), tables: Vec::new(), wide: A::BYTES == 8 })
    }

    /// x64 の C のランタイム `name` (中身は `bytes`) を置いて読み込んだ DLL に並べる。初期化の関数は、ほかの DLL と同じ知らせで呼ぶ。
    ///
    /// # 契約
    /// - 拒む: DLL を読めないか、置けなければ `End`
    /// - 後: `name` の export を引ける @test(sake::guests x64crt::the_default_host_matches_windows)
    /// - 失敗: 変えうる self, env — 途中まで置いて止まる
    pub(in crate::win) fn load_wide_runtime(&mut self, env: &mut Env<'_>, name: &str, bytes: &[u8], bind: fn(&mut Windows, &Import) -> Result<u32, End>) -> Result<(), End> {
        let image = crate::pe::parse_dll::<u64>(bytes).map_err(End::BadImage)?;
        let module = self.place_module(env, image, bind, name.to_owned(), [SYSTEM_DIR, name].concat())?;
        self.core.modules.push(module);
        Ok(())
    }

    /// 新しく読み込んだ (番号のまだ無い) DLL に、置いた順の番号をつける。Windows は `roots` を順に置き、その後、置いた順に
    /// それぞれの import する DLL を置く (幅優先。Windows は import する DLL のファイルを並べて読み、並べた DLL どうしの順は動かすたびに変わる)。
    /// つけた番号がそのまま辿る順の列になる。
    ///
    /// # 契約
    /// - 拒む: 番号があふれれば内部の不変条件の違反
    /// - 後: 新しい DLL の番号は前からの DLL の番号より大きく、`roots` から幅優先の順 @test(sake::guests loadplug::the_default_host_matches_windows) @test(sake::guests tls::the_default_host_matches_windows)
    pub(in crate::win) fn number_placed<'a>(&mut self, roots: impl Iterator<Item = &'a str>) -> Result<(), End> {
        let mut open = self.last_placed();
        for root in roots {
            self.number_next(self.core.modules.iter().position(|loaded| loaded.name == root))?;
        }
        while open < self.last_placed() {
            open = open.saturating_add(1);
            self.number_needs(open)?;
        }
        Ok(())
    }

    /// 最後につけた、置いた順の番号。
    fn last_placed(&self) -> u32 {
        self.core.modules.iter().map(|loaded| loaded.placed).max().absent(Absent::Empty, 0)
    }

    /// 番号 `placed` の DLL の import するゲストの DLL に、import の順に番号をつける。
    ///
    /// # 契約
    /// - 拒む: 番号があふれれば内部の不変条件の違反
    /// - 後: 番号 `placed` の DLL の import する DLL の全てに番号がある @test(sake::guests loadplug::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), End>)]
    fn number_needs(&mut self, placed: u32) -> Result<(), End> {
        let Some(at) = self.core.modules.iter().position(|loaded| loaded.placed == placed) else { return Ok(()) };
        let count = self.core.modules.get(at).map(|loaded| loaded.needs.len()).absent(Absent::PastEnd, 0);
        for import in 0..count {
            let name = self.core.modules.get(at).and_then(|loaded| loaded.needs.get(import));
            let needed = name.and_then(|name| self.core.modules.iter().position(|loaded| loaded.name == *name));
            self.number_next(needed)?;
        }
        Ok(())
    }

    /// 並びの `at` 番目の DLL に番号が無ければ、最後の番号の次をつける。
    #[flux_rs::spec(fn(&mut Self, Option<usize>) -> Result<(), End>)]
    fn number_next(&mut self, at: Option<usize>) -> Result<(), End> {
        let next = self.last_placed().checked_add(1).ok_or(state("DLL を置いた順の番号があふれた"))?;
        if let Some(module) = at.and_then(|at| self.core.modules.get_mut(at)).filter(|module| module.placed == 0) {
            module.placed = next;
        }
        Ok(())
    }
}
