//! DLL の入口の、差し込みと知らせ。

use super::*;

impl Windows {
    /// 実行中に読んだゲストの DLL `found` と、`root` が import する読み込んでいないゲストの DLL を、依存の先から置く。`altered` なら実行ファイルと同じ所の DLL は使わない。
    ///
    /// # 契約
    /// - 拒む: [`Windows::load_library`] の拒むもの
    /// - 後: 新しく置いた DLL の名前を初期化の順に返す。C のランタイム ([`table_runtime`] を除く) の他は放せる DLL で、`root` の読み込んだ数は 1。新しく読み込んだ表の DLL は数で持つ @test(sake::guests loadplug::the_default_host_matches_windows)
    pub(in crate::win) fn place_plugs(&mut self, env: &mut Env<'_>, root: &str, found: BTreeMap<String, Plug>, altered: bool) -> Result<Vec<String>, End> {
        let first = self.core.modules.len();
        let mut shelf = core::mem::take(&mut self.core.libraries);
        let mut usable = Libraries::new();
        let mut aside = Libraries::new();
        while let Some((name, library)) = shelf.pop_first() {
            let hidden = found.contains_key(&name) || (altered && matches!(library.bytes, Contents::Beside(_)));
            if hidden { &mut aside } else { &mut usable }.insert(name, library);
        }
        let brought: Vec<String> = found.keys().cloned().collect();
        usable.extend(found.into_iter().map(|(name, plug)| (name, Library { path: plug.path, bytes: Contents::Beside(plug.bytes) })));
        self.core.libraries = usable;
        let before: Vec<String> = self.own.kernel32.ledger.imported();
        self.load_library(env, root, &mut Vec::new())?;
        self.number_placed(std::iter::once(root))?;
        for name in &brought {
            self.core.libraries.remove(name);
        }
        self.core.libraries.append(&mut aside);
        let tables = self.own.kernel32.ledger.release_imports(&before);
        let mut placed = Vec::new();
        for module in self.core.modules.iter_mut().skip(first) {
            module.pinned = runtime(&module.name).is_some() && !table_runtime(&module.name);
            if module.name == root {
                module.loads = 1;
                module.tables.clone_from(&tables);
            }
            placed.push(module.name.clone());
        }
        Ok(placed)
    }

    /// 実行中に置いたゲストの DLL `name` を外す。
    ///
    /// # 契約
    /// - 拒む: 読み込んでいなければ内部の不変条件の違反、外せなければ `End`
    /// - 後: イメージのマッピングと確保の記録と書き換えたページの記録を消し、モジュールの並びから外し、新しく読み込んだ表の DLL の数を戻す @test(sake::guests loadplug::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — 並びから外した後で止まる
    pub(in crate::win) fn remove_plug(&mut self, env: &mut Env<'_>, name: &str) -> Result<(), End> {
        let index = self.core.modules.iter().position(|loaded| loaded.name == name).ok_or(state("外す DLL が無い"))?;
        let module = self.core.modules.remove(index);
        self.own.kernel32.ledger.drop_loads(&module.tables);
        let end = Region { base: module.base, len: module.size }.pages().end;
        self.core.patched_pages.retain(|page| !(module.base..end).contains(page));
        self.release(env, Va::new(module.base))
    }

    /// `reason` で知らせる関数と引数 (関数、イメージの基底、三つ目の引数)。DLL の初期化の関数を
    /// 初期化の順に (スレッドの初めは置いた順に、終わるときは初期化の逆の順に) 並べ、実行ファイルの TLS の関数はどちらでも DLL の後に
    /// 並べる (Windows 実機の順)。
    #[flux_rs::spec(fn(&Self, &mut Env, TlsReason) -> Result<Vec<(u32, u32, u32)>, End>)]
    pub fn notices(&self, env: &mut Env<'_>, reason: TlsReason) -> Result<Vec<(u32, u32, u32)>, End> {
        // 静的に読み込んだ DLL の初めと、プロセスの終わりでは、三つ目の引数は NULL でない。
        let reserved = match reason {
            TlsReason::ProcessAttach | TlsReason::ProcessDetach => 1,
            TlsReason::ThreadAttach | TlsReason::ThreadDetach => 0,
        };
        let thread = matches!(reason, TlsReason::ThreadAttach | TlsReason::ThreadDetach);
        let mut dlls: Vec<(u32, u32, u32)> = Vec::new();
        for loaded in &self.core.modules {
            if let Some(entry) = loaded.entry
                && (!thread || loaded.thread_calls)
            {
                dlls.push((entry, loaded.base, reserved));
            }
        }
        if reason == TlsReason::ThreadAttach {
            dlls.sort_by_key(|(_, base, _)| self.core.modules.iter().find(|loaded| loaded.base == *base).map(|loaded| loaded.placed));
        }
        let tls: Vec<(u32, u32, u32)> = match self.exe_tls() {
            Some(dir) => self.tls_callbacks(env, dir)?.into_iter().map(|callback| (callback, self.core.image_base, 0)).collect(),
            None => Vec::new(),
        };
        Ok(match reason {
            TlsReason::ProcessAttach | TlsReason::ThreadAttach => dlls.into_iter().chain(tls).collect(),
            TlsReason::ProcessDetach | TlsReason::ThreadDetach => dlls.into_iter().rev().chain(tls).collect(),
        })
    }

    /// 実行ファイルの TLS のディレクトリ。x64 の実行ファイルの分は、32 ビットのスレッドが写さないように x64 の側が持つ。
    ///
    /// # 契約
    /// - 後: 動いている実行ファイルの TLS のディレクトリ @test(sake::guests tls::the_default_host_matches_windows) @test(sake::guests x64tls::the_default_host_matches_windows)
    #[must_use]
    pub fn exe_tls(&self) -> Option<crate::pe::Tls> {
        self.core.tls.or(self.win64.tls)
    }

    /// 知らせる関数の `index` 番目が DLL の初期化の関数なら、その DLL の名前。
    pub(in crate::win) fn notice_module(&self, entry: u32) -> Option<&str> {
        self.core.modules.iter().find(|loaded| loaded.entry == Some(entry)).map(|loaded| loaded.name.as_str())
    }
}
