//! 書き出された名前から番地を引く。

use super::*;

impl Windows {
    /// sake の C のランタイムの DLL `module` の export `symbol` の番地。読み込んでいなければ先に置く。
    ///
    /// # 契約
    /// - 拒む: 置けないか、export が無ければ `End`
    /// - 後: `module` は読み込んであり、プロセスの終わりまで放さない。初期化の関数を持たない DLL だけに使う @test(sake::guests comgraph::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — 置いた後で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Env, &str, &str) -> Result<u32, End>)]
    pub fn runtime_export(&mut self, env: &mut Env<'_>, module: &str, symbol: &str) -> Result<u32, End> {
        let fresh = !self.core.modules.iter().any(|loaded| loaded.name == module);
        if fresh {
            let placed = self.place_plugs(env, module, BTreeMap::new(), false)?;
            if self.core.modules.iter().any(|loaded| placed.contains(&loaded.name) && loaded.entry.is_some()) {
                return Err(state("読み込みの知らせの要るランタイム"));
            }
        }
        // COM が持つので、ゲストが FreeLibrary で放しても外れない。何が読み込まれているかは COM の動作の印 ([`super::companions::Deed`]) が表す。
        let held = self.core.modules.iter_mut().find(|loaded| loaded.name == module).ok_or(state("置いたランタイムが無い"))?;
        held.pinned = true;
        let tables = if fresh { core::mem::take(&mut held.tables) } else { Vec::new() };
        if fresh {
            // COM はクラスの登録にあるパスで読み込む。
            held.path = [SYSTEM_DIR, module].concat();
        }
        self.own.kernel32.ledger.drop_loads(&tables);
        self.export(module, &Symbol::Name(symbol.to_owned()))
    }

    /// アドレス `at` を含むイメージ (実行ファイルか読み込んだ DLL) の印が、そこを例外のハンドラとして
    /// 呼ぶのを許すか。どのイメージにも無ければ許す。
    ///
    /// # 契約
    /// - 後: 含むイメージがあればその印 ([`crate::pe::Handlers::allow`]) の答え、無ければ真 @test(sake::guests sehunhandled::the_default_host_matches_windows)
    pub(in crate::win) fn image_allows(&self, at: u32) -> bool {
        self.core.guest_image_at(at).is_none_or(|(_, rva, handlers)| handlers.allow(rva))
    }

    /// 読み込んだ DLL `module` の export `symbol` のアドレス。転送なら転送先を引く。
    #[flux_rs::spec(fn(&mut Self, &str, &Symbol) -> Result<u32, End>)]
    pub(in crate::win) fn export(&mut self, module: &str, symbol: &Symbol) -> Result<u32, End> {
        let missing = || {
            let symbol = match symbol {
                Symbol::Name(text) => text.clone(),
                Symbol::Ordinal(ordinal) => format!("#{ordinal}"),
            };
            End::Unsupported(Unsupported::MissingExport { module: file_name(module).into_owned(), symbol })
        };
        self.find_export(module, symbol)?.ok_or_else(missing)
    }

    /// 読み込んだ DLL `module` の export `symbol` のアドレス。無ければ `None`。転送なら転送先を引く。
    ///
    /// # 契約
    /// - 拒む: 読み込んでいない DLL、または転送先を引けなければ `End`
    /// - 後: export のアドレス (転送なら転送先のアドレス)、無い export は `None` @test(sake::guests modules::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 転送先の入口を作った後で止まりうる
    #[flux_rs::spec(fn(&mut Self, &str, &Symbol) -> Result<Option<u32>, End>)]
    pub(in crate::win) fn find_export(&mut self, module: &str, symbol: &Symbol) -> Result<Option<u32>, End> {
        let name = file_name(module);
        let loaded = self.core.modules.iter().find(|loaded| loaded.name == name).ok_or(state("読み込んでいない DLL の export"))?;
        let found = match symbol {
            Symbol::Name(text) => loaded.exports.by_name(text),
            Symbol::Ordinal(ordinal) => loaded.exports.by_ordinal(u32::from(*ordinal)),
        };
        match found.cloned() {
            None => Ok(None),
            Some(Export::Code(rva)) => Ok(Some(At { base: loaded.base, offset: rva }.address())),
            Some(Export::Forward(target)) => self.forward(&target).map(Some),
        }
    }

    /// 実行ファイル自身の export `symbol` のアドレス。無ければ `None`。転送なら転送先を引く。
    ///
    /// # 契約
    /// - 拒む: 転送先を引けなければ `End`
    /// - 後: 実行ファイルの export のアドレス (転送なら転送先のアドレス)、無い export は `None` @test(sake::guests dynamic::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 転送先の入口を作った後で止まりうる
    #[flux_rs::spec(fn(&mut Self, &Symbol) -> Result<Option<u32>, End>)]
    pub(in crate::win) fn find_image_export(&mut self, symbol: &Symbol) -> Result<Option<u32>, End> {
        let found = match symbol {
            Symbol::Name(text) => self.core.image_exports.by_name(text),
            Symbol::Ordinal(ordinal) => self.core.image_exports.by_ordinal(u32::from(*ordinal)),
        };
        match found.cloned() {
            None => Ok(None),
            Some(Export::Code(rva)) => Ok(Some(At { base: self.core.image_base, offset: rva }.address())),
            Some(Export::Forward(target)) => self.forward(&target).map(Some),
        }
    }

    /// 転送 (`MODULE.Name` か `MODULE.#序数`) の先のアドレス。
    #[flux_rs::spec(fn(&mut Self, &str) -> Result<u32, End>)]
    fn forward(&mut self, target: &str) -> Result<u32, End> {
        let (module, rest) = target.rsplit_once('.').ok_or(state("転送の形"))?;
        let symbol = match rest.strip_prefix('#').map(str::parse::<u16>) {
            Some(Ok(ordinal)) => Symbol::Ordinal(ordinal),
            Some(Err(_)) | None => Symbol::Name(rest.to_owned()),
        };
        if self.beside_exe(module) {
            if !self.core.modules.iter().any(|loaded| loaded.name == file_name(module)) {
                return Err(End::Unsupported(Unsupported::Forward(target.to_owned())));
            }
            return self.export(module, &symbol);
        }
        if let Some(addr) = self.guest_entry(module, &symbol)? {
            return Ok(addr);
        }
        let import = Import { module: module.into(), symbol, slot: 0 };
        self.host_gate(&import).ok_or(End::Unsupported(Unsupported::TooManyImports))
    }
}
