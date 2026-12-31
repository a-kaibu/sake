//! 呼んだプログラムのメモリの読み書き。

use super::*;
use sake_winapi::step::Halt;

impl<'e, D: DllState> Ctx<'_, 'e, D> {
    /// オブジェクト `object` の仮想関数の表の `slot` 番目の関数の番地。表と番地はプログラムの番地の幅で読む。
    ///
    /// # 契約
    /// - 拒む: 読めなければ access violation の答え、4 GB 以上の番地と kome の失敗なら `End`
    /// - 後: 表の語 @test(sake::guests errinfo::the_default_host_matches_windows) @test(sake::guests x64dragdrop::the_default_host_matches_windows)
    pub fn method_at(&mut self, ComObject(object): ComObject, slot: u32) -> Result<Result<u32, Reply>, End> {
        let word = if self.view().is_wide() { Word::Wide } else { Word::Narrow };
        let table = match self.pointer_at(Va::new(object), word)? {
            Ok(table) => table,
            Err(reply) => return Ok(Err(reply)),
        };
        self.pointer_at(Va::new(Indexed { base: table, index: slot }.address_in(word)), word)
    }

    /// `at` に置かれた `word` 幅の番地。
    ///
    /// # 契約
    /// - 拒む: 読めなければ access violation の答え、4 GB 以上の番地と kome の失敗なら `End`
    /// - 後: その番地 @test(sake::guests errinfo::the_default_host_matches_windows) @test(sake::guests x64dragdrop::the_default_host_matches_windows)
    pub fn pointer_at(&mut self, at: Va, word: Word) -> Result<Result<u32, Reply>, End> {
        match word {
            Word::Narrow => self.read_or_raise::<u32>(at),
            Word::Wide => match self.read_or_raise::<u64>(at)? {
                Ok(wide) => u32::try_from(wide).map(Ok).map_err(|_| state("4 GB 以上の番地のオブジェクト")),
                Err(reply) => Ok(Err(reply)),
            },
        }
    }

    /// ゲストの `addr` から `T` を読む。触れられなければ、呼んだ位置の access violation の答え。
    pub fn read_or_raise<T: super::super::abi::Layout>(&mut self, addr: Va) -> Result<Result<T, Reply>, End> {
        super::super::abi::Guest::or_raise(super::super::abi::read_value::<T>(self.win.core.process, self.env, addr), self.at)
    }

    /// ゲストの `addr` へ `bytes` を書く。触れられなければ、呼んだ位置の access violation の答え。
    #[flux_rs::spec(fn(&mut Self, Va, &[u8]) -> Result<Result<(), Reply>, End>)]
    pub fn write_or_raise(&mut self, addr: Va, bytes: &[u8]) -> Result<Result<(), Reply>, End> {
        super::super::abi::Guest::or_raise(super::super::abi::write_bytes(self.win.core.process, self.env, addr, bytes), self.at)
    }

    /// 呼び出し元が引数を捨てる (cdecl の) 関数の、スタックに積まれた `N` 語の引数。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無ければ `End`
    /// - 後: 戻り番地の次からの語。触れられなければ呼んだ位置の access violation の答え @test(sake::guests trialmisc::the_default_host_matches_windows)
    /// - 失敗: 変えうる self.env — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&mut Self) -> Result<Result<[u32; N], Reply>, End>)]
    pub fn stacked<const N: usize>(&mut self) -> Result<Result<[u32; N], Reply>, End> {
        let first = self.stack_args()?;
        self.read_or_raise(first)
    }

    /// 呼び出し元が積んだ一つ目の引数の番地。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無ければ `End`
    /// - 後: 戻り番地の次の番地 @test(sake::guests trialmisc::the_default_host_matches_windows)
    pub fn stack_args(&self) -> Result<Va, End> {
        let thread = self.win.core.threads.get(&self.at.thread).ok_or(super::super::state("スレッドの状態が無い"))?;
        Ok(Va::new(thread.cpu.reg(sake_cpu::Reg::Esp)).wrapping_add(4))
    }

    /// ゲストの `addr` の 32 ビットの値を `change` で書き換えて前の値を返す。触れられなければ、呼んだ位置の書く access violation の答え。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: `change(前の値)` を書いて前の値、書けなければ呼んだ位置の書く access violation の答え (読めない所でも書く触れ方) @test(sake::guests intercmp::the_default_host_matches_windows)
    #[flux_rs::spec(fn<F>(&mut Self, Va, F) -> Result<Result<u32, Reply>, End>)]
    pub fn modify_or_raise<F: Fn(u32) -> u32>(&mut self, addr: Va, change: F) -> Result<Result<u32, Reply>, End> {
        super::super::abi::Guest::or_raise(super::super::abi::modify_u32(self.win.core.process, self.env, addr, change), self.at)
    }

    /// 続けた読み書き ([`super::abi::batch`]) の結果 `result` の、触れられなかった番地を、呼び出したスレッドのアクセス違反の例外の答えにする。
    pub fn or_raise<T>(&self, result: Result<T, sake_cpu::exec::MemFault>) -> Result<T, Reply> {
        result.map_err(|fault| Reply::Raise(super::super::access_violation(self.at.eip, fault)))
    }

    /// `interface` の COM の区画をゲストのメモリに作る (ole32 の区画の表。COM を返す DLL が共に使う)。
    ///
    /// # 契約
    /// - 拒む: 区画を作れなければ `End` (尽きれば `Limit`)
    /// - 後: 新しい区画の番地 @test(sake-ddraw::ddraw ddraw::the_ddraw_scenario_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Interface) -> Result<u32, End>)]
    pub fn com_object(&mut self, interface: &'static Interface) -> Result<u32, End> {
        self.win.com_new(self.env, interface)?.map_err(End::Limit)
    }

    /// [`Ctx::com_object`] で作った COM の区画 `addr` を空ける。
    ///
    /// # 契約
    /// - 前: `addr` は [`Ctx::com_object`] で作って空けていない区画 @caller
    /// - 拒む: 区画を空けられなければ `End`
    /// - 後: 区画が空きに戻る @test(sake-ddraw::ddraw ddraw::the_ddraw_scenario_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), End>)]
    pub fn free_com_object(&mut self, addr: u32) -> Result<(), End> {
        self.win.com_free(self.env, addr)
    }

    /// Direct3D の資源の中身を置く `len` バイトの領域 (中身は 0) をゲストのメモリに確保する (kernel32 の仮想メモリ)。
    ///
    /// # 契約
    /// - 拒む: 確保できなければ `End` (尽きれば `Limit`)
    /// - 後: 確保した領域の先頭 @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<Va, End>)]
    pub fn surface_memory(&mut self, len: u32) -> Result<Va, End> {
        let pages = PageLen::covering(len).ok_or(End::Limit(kome::Resource::BackingBytes))?;
        self.pages(pages, Origin::Surface)
    }

    /// 使い道 `origin` の `len` バイトの領域 (中身は 0) をゲストのメモリに確保する (kernel32 の仮想メモリ)。
    ///
    /// # 契約
    /// - 拒む: 確保できなければ `End` (尽きれば `Limit`)
    /// - 後: 確保した領域の先頭 @test(sake::guests palrgb::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, PageLen, Origin) -> Result<Va, End>)]
    pub fn pages(&mut self, len: PageLen, origin: Origin) -> Result<Va, End> {
        self.win.allocate(self.env, len, origin)?.map_err(End::Limit)
    }

    /// [`Ctx::pages`] と同じ領域を、処理の関数の借りる口から取る。
    ///
    /// # 契約
    /// - 拒む: 確保できなければ `Halt` (尽きれば `Exhausted`)
    /// - 後: 確保した領域の先頭 @test(sake::guests dxfont::the_default_host_matches_windows)
    pub fn reserve(&mut self, len: PageLen, origin: Origin) -> Result<Va, Halt> {
        self.pages(len, origin).map_err(super::super::step::stopped)
    }

    /// [`Ctx::pages`] か [`Ctx::surface_memory`] で確保した領域を返す。
    ///
    /// # 契約
    /// - 前: `base` は確保した領域の先頭 @caller
    /// - 拒む: 返せなければ `End`
    /// - 後: 領域が無い @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Va) -> Result<(), End>)]
    pub fn free_pages(&mut self, base: Va) -> Result<(), End> {
        self.win.release(self.env, base)
    }

    /// プロセス全体とメモリの入口。DLL の間の口 (`win/<DLL>/needs.rs`) だけが使う。
    pub const fn whole(&mut self) -> (&mut Windows, &mut Env<'e>) {
        (self.win, self.env)
    }

    /// プロセス全体を読む。DLL の間の口 (`win/<DLL>/needs.rs`) だけが使う。
    #[must_use]
    pub const fn view(&self) -> &Windows {
        self.win
    }
}
