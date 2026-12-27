//! kernel32 がプロセス全体に頼むこと。kernel32 の処理の関数が自分の状態 ([`super::Kernel32`]) と
//! プロセスの核の外 (仮想メモリ・スレッド・モジュール・境界の入口など、プロセス全体の操作) へ手を伸ばすのは、
//! ここの関数を通すときだけ。

use crate::win::args::{DataLength, Number, Protection};
use kome::{ObjectId, Resource, ThreadId};

use crate::end::End;
use crate::guest::{PageLen, Va};
use crate::win::leaf::Requests;
use crate::win::ctx::{Ctx, DllState};
use crate::win::kernel32::vm::Origin;
use sake_ordered::BTreeMap;
use crate::pe::Symbol;
use crate::win::error::WinError;
use crate::win::kernel32::vm::BasicInfo;
use crate::win::kernel32::vm::look::Look;
use crate::win::word::Word;
use crate::win::{GateTarget, Lifespan, Reply, Start, ThreadState, TlsReason, state};
use super::Kernel32;
use super::dynamic::TablePath;

/// 消えたスレッドの記録の終了の資源 (`last`) を、プロセスが生きていれば手放す。
///
/// # 契約
/// - 前: `last` は [`records::Records`] が記録を消したときに返した資源 @caller
/// - 拒む: 終了の資源を手放せなければ `End`
/// - 後: `last` があってプロセスが生きていれば、それを手放す @test(sake::guests threadexit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手放す途中で止まる
pub(super) fn release_exit(ctx: &mut Ctx<'_, '_, Kernel32>, last: Option<ObjectId>) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.release_exit(env, last)
}

/// 動いているプログラムの番地の幅。
///
/// # 契約
/// - 後: [`crate::win::Windows::word`] の幅 @test(sake::guests x64locks::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
#[must_use]
pub const fn word(ctx: &Ctx<'_, '_, Kernel32>) -> Word {
    ctx.view().word()
}

/// 実行ファイルのファイルの名前 (パスの最後の部分)。
#[must_use]
pub fn exe_file_name<'a>(ctx: &'a Ctx<'_, '_, Kernel32>) -> &'a str {
    ctx.view().exe_file_name()
}

/// 番号 `id` のスレッドが、休んでいるプロセスに動いているか。
///
/// # 契約
/// - 後: 他の、終わっていないプロセスに番号 `id` のスレッドがあれば真 @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[must_use]
pub fn foreign_thread(ctx: &Ctx<'_, '_, Kernel32>, id: u32) -> bool {
    ctx.view().foreign_thread(id)
}

/// 始まりから全てのプロセスが使った CPU の時間 (ナノ秒)。
///
/// # 契約
/// - 後: [`crate::win::Windows::charge`] で付けた時間の和 @test(sake::cputime computing_threads_are_charged_the_cpu_time)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 時間はどの値でも (覚えた値を返すだけ)
#[must_use]
pub const fn busy_nanos(ctx: &Ctx<'_, '_, Kernel32>) -> u64 {
    ctx.view().busy_nanos()
}

/// 終わっていないプロセスの、プロセス ID の順の一覧。
///
/// # 契約
/// - 後: 終わっていないプロセスを一つずつ、プロセス ID の順に @test(sake::guests childsnap::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
#[must_use]
pub fn running_processes<'a>(ctx: &'a Ctx<'_, '_, Kernel32>) -> Vec<super::process::Member<'a>> {
    ctx.view().running_processes()
}

/// ゲストの DLL (C のランタイムか、KnownDLLs でない名前) で、中身があるか既に読み込んだか。
#[must_use]
pub fn beside_exe(ctx: &Ctx<'_, '_, Kernel32>, module: &str) -> bool {
    ctx.view().beside_exe(module)
}

/// 読み込んだ表の DLL のハンドル (初めてならページを置く)。読み込んでいなければ `None`。
///
/// # 契約
/// - 前: `stem` は互換層が作る DLL の名前 @caller
/// - 拒む: ページを置けなければ `Resource` の失敗
/// - 後: import に書かれたか読み込まれたままなら、その DLL のハンドル @test(sake::guests dynamic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ページを置く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (探すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str) -> Result<Option<u32>, End>)]
pub fn table_handle(ctx: &mut Ctx<'_, '_, Kernel32>, stem: &str) -> Result<Option<u32>, End> {
    let (win, env) = ctx.whole();
    win.table_handle(env, stem)
}

/// DLL `stem` が、読み込んだ表の DLL か動作と一緒に読み込まれているか。
///
/// # 契約
/// - 後: [`crate::win::Windows::companion`] の答え @test(sake::guests procmods::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
#[must_use]
pub fn companion(ctx: &Ctx<'_, '_, Kernel32>, stem: &str) -> bool {
    ctx.view().companion(stem)
}

/// 表の DLL `stem` を名前で読み込むと最後のエラーに書かれる値 (読み込んだと数える前に尋ねる)。
///
/// # 契約
/// - 拒む: [`crate::win::Windows::left_by_load`] の拒むもの
/// - 後: 書く値、変えないなら `None` @test(sake::guests loadpairs::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub fn left_by_load(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, stem: &str) -> Result<Option<WinError>, End> {
    ctx.view().left_by_load(api, stem)
}

/// ハンドル `base` の表の DLL の名前。
///
/// # 契約
/// - 拒む: なし
/// - 後: `base` にページを置いた表の DLL の名前、無ければ `None` @test(sake::guests dynamic::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[must_use]
pub fn table_named(ctx: &Ctx<'_, '_, Kernel32>, base: u32) -> Option<String> {
    ctx.view().table_named(base)
}

/// 表の DLL `stem` が、読み込まれているか、読み込まれた DLL や動作と一緒に読み込まれているか。
///
/// # 契約
/// - 後: [`crate::win::Windows::table_present`] の答え @test(sake::guests dwmods::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[must_use]
pub fn table_present(ctx: &Ctx<'_, '_, Kernel32>, stem: &str) -> bool {
    ctx.view().table_present(stem)
}

/// 実行ファイル自身の export `symbol` のアドレス。無ければ `None`。転送なら転送先を引く。
///
/// # 契約
/// - 拒む: 転送先を引けなければ `End`
/// - 後: 実行ファイルの export のアドレス (転送なら転送先のアドレス)、無い export は `None` @test(sake::guests dynamic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 転送先の入口を作った後で止まりうる
///
/// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (探すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &Symbol) -> Result<Option<u32>, End>)]
pub fn find_image_export(ctx: &mut Ctx<'_, '_, Kernel32>, symbol: &Symbol) -> Result<Option<u32>, End> {
    ctx.whole().0.find_image_export(symbol)
}

/// 読み込んだ DLL `module` の export `symbol` のアドレス。無ければ `None`。転送なら転送先を引く。
///
/// # 契約
/// - 拒む: 読み込んでいない DLL、または転送先を引けなければ `End`
/// - 後: export のアドレス (転送なら転送先のアドレス)、無い export は `None` @test(sake::guests modules::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 転送先の入口を作った後で止まりうる
///
/// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (探すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &Symbol) -> Result<Option<u32>, End>)]
pub fn find_export(ctx: &mut Ctx<'_, '_, Kernel32>, module: &str, symbol: &Symbol) -> Result<Option<u32>, End> {
    ctx.whole().0.find_export(module, symbol)
}

/// kernel32 の `symbol` がゲストの中で動く関数なら、kernelbase.dll のその export のアドレス。
///
/// 篩型で絞らない: アドレスは kernelbase.dll を置いた所によって決まる。
///
/// # 契約
/// - 拒む: ゲストの中で動く関数でなければ `Ok(None)`。kernelbase.dll の export が無ければ `End`
/// - 後: kernelbase.dll の同じ名前の export のアドレス @test(sake::guests dynamic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — export を引けないと分かった所で止まる
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, &str, &Symbol) -> Result<Option<u32>, End>)]
pub fn guest_entry(ctx: &mut Ctx<'_, '_, Kernel32>, module: &str, symbol: &Symbol) -> Result<Option<u32>, End> {
    ctx.whole().0.guest_entry(module, symbol)
}

/// x64 のプログラムが DLL `module` (".dll" を外した小文字) の `name` を呼ぶ番地。
pub fn wide_entry(ctx: &mut Ctx<'_, '_, Kernel32>, module: &str, name: &str) -> Result<u32, End> {
    ctx.whole().0.wide_entry(module, name)
}

/// 名前から引いた、ゲストの呼べる入口。
#[derive(Debug)]
pub enum Entry {
    /// 実装のある関数。
    Api(&'static crate::win::api::Api),
    /// Windows の DLL は export し、sake に無い関数 (呼ばれたら止まる)。
    Missing {
        /// DLL のファイル名。
        module: String,
        /// 名前か、`#` を付けた序数。
        symbol: String,
    },
}

/// 境界の入口 `target` のアドレス (無ければ新しい入口を作る)。入口が尽きたら `None`。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Entry) -> Option<u32>)]
pub fn gate_address(ctx: &mut Ctx<'_, '_, Kernel32>, entry: Entry) -> Option<u32> {
    let target = match entry {
        Entry::Api(row) => GateTarget::Api(row),
        Entry::Missing { module, symbol } => GateTarget::Missing { module, symbol },
    };
    ctx.whole().0.gate_address(target)
}

/// 利用者の範囲に `len` の読み書きできる確保を取り、`origin` として記録する。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。場所か資源が無ければ `Ok(Err(資源))` (何も記録しない)
/// - 後: 利用者の範囲の最も低い空きに読み書きできる確保を置き、記録してその先頭を返す @test(sake::guests vquery::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確定の途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, PageLen, Origin) -> Result<Result<Va, Resource>, End>)]
pub fn allocate(ctx: &mut Ctx<'_, '_, Kernel32>, len: PageLen, origin: Origin) -> Result<Result<Va, Resource>, End> {
    let (win, env) = ctx.whole();
    win.allocate(env, len, origin)
}

/// [`crate::win::Windows::system_block`]: システムの範囲に `len` バイトの読み書きできる領域を取る。
///
/// # 契約
/// - 前: `len` はページの倍数 @caller
/// - 拒む: kome の失敗なら `End`。場所が無ければ `Ok(Err(資源))`
/// - 後: システムの範囲の最も低い空きに置いた領域の先頭 @test(sake::guests csreinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保の途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Result<Va, Resource>, End>)]
pub(super) fn system_block(ctx: &mut Ctx<'_, '_, Kernel32>, len: u32) -> Result<Result<Va, Resource>, End> {
    let (win, env) = ctx.whole();
    win.system_block(env, len)
}

/// 予約して先頭だけを確定する大きさ。
#[derive(Clone, Copy, Debug)]
pub struct Reserving {
    /// 予約する大きさ。
    pub len: u32,
    /// 先頭から確定する大きさ。
    pub commit: u32,
}

/// [`crate::win::Windows::reserve_committing`]: `len` バイトを予約し、先頭の `commit` バイトを確定する。
///
/// # 契約
/// - 前: `len` と `commit` はページの倍数で、`commit` は `len` 以下 @caller
/// - 拒む: kome の失敗なら `End`。場所か資源が無ければ `Ok(Err(資源))`
/// - 後: 予約して先頭を確定した確保の先頭 @test(sake::guests heapcommit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 予約した後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Reserving, Origin) -> Result<Result<Va, Resource>, End>)]
pub fn reserve_committing(ctx: &mut Ctx<'_, '_, Kernel32>, asked: Reserving, origin: Origin) -> Result<Result<Va, Resource>, End> {
    let (win, env) = ctx.whole();
    win.reserve_committing(env, asked.len, asked.commit, origin)
}

/// [`crate::win::Windows::commit_reserved`]: 予約した中の `[first, first + len)` を確定する。
///
/// # 契約
/// - 前: 範囲は予約した確保の中の、まだ確定していないページ @caller
/// - 拒む: kome の失敗なら `End`。資源が足りなければ `Ok(Err(資源))`
/// - 後: 範囲を確定して読み書きできるようにする @test(sake::guests heapcommit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確定したページを戻す途中で止まる
///
/// 篩型で絞らない: 番地と長さはどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32) -> Result<Result<(), Resource>, End>)]
pub(super) fn commit_reserved(ctx: &mut Ctx<'_, '_, Kernel32>, first: u32, len: u32) -> Result<Result<(), Resource>, End> {
    let (win, env) = ctx.whole();
    win.commit_reserved(env, first, len)
}

/// [`crate::win::Windows::allocate`] で取った確保を外し、記録を消す。
pub fn release(ctx: &mut Ctx<'_, '_, Kernel32>, base: Va) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.release(env, base)
}

/// 呼んだスレッドがローダの錠に入る ([`crate::win::Windows::loader_enter`])。待つなら、空いてから同じ関数を初めからやり直す。
pub fn loader_enter(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<Option<Reply>, End> {
    let thread = ctx.thread();
    let (win, env) = ctx.whole();
    win.loader_enter(env, thread, crate::win::LoaderResume::Entry)
}

/// 呼んだスレッドがローダの錠から出る ([`crate::win::Windows::loader_leave`])。
pub fn loader_leave(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<(), End> {
    let thread = ctx.thread();
    let (win, env) = ctx.whole();
    win.loader_leave(env, thread)
}

/// 読んだゲストの DLL を置く ([`crate::win::Windows::place_plugs`])。
pub(super) fn place_plugs(ctx: &mut Ctx<'_, '_, Kernel32>, root: &str, found: sake_ordered::BTreeMap<String, crate::win::modules::Plug>, altered: bool) -> Result<Vec<String>, End> {
    let (win, env) = ctx.whole();
    win.place_plugs(env, root, found, altered)
}

/// 置いたゲストの DLL を外す ([`crate::win::Windows::remove_plug`])。
pub(super) fn remove_plug(ctx: &mut Ctx<'_, '_, Kernel32>, name: &str) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.remove_plug(env, name)
}

/// 名前のモジュールの基底。
///
/// # 契約
/// - 拒む: パスを含む名前と、一度も読み込んでいない互換層が作る DLL の名前は `Unsupported`
/// - 後: 実行ファイルのファイルの名前なら実行ファイルの基底、読み込んだ DLL ならその基底、読み込んだ表の DLL ならそのハンドル、どれでもなければ `None` @test(sake::guests modules::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表の DLL のページを置く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (探すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &str) -> Result<Option<u32>, End>)]
pub fn module_named(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: &str) -> Result<Option<u32>, End> {
    let (win, env) = ctx.whole();
    win.module_named(env, api, name)
}

/// 見つけた基底を返すか、NULL と ERROR_MOD_NOT_FOUND で失敗する。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ失敗
/// - 後: 見つかれば基底 (最後のエラーは変えない)、無ければ NULL と ERROR_MOD_NOT_FOUND @test(sake::guests modules::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Option<u32>) -> Result<Reply, End>)]
pub fn module_reply(ctx: &mut Ctx<'_, '_, Kernel32>, found: Option<u32>) -> Result<Reply, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    win.module_reply(env, at, found)
}

/// `VirtualFree`。
///
/// # 契約
/// - 拒む: 領域の途中からの長さ 0 の MEM_DECOMMIT、または外せなければ `End`
/// - 後: MEM_RELEASE は領域の先頭で長さ 0 なら領域を全て外す。MEM_DECOMMIT は領域の中の確定したページを予約へ戻す。違えば INVALID_PARAMETER か INVALID_ADDRESS @test(sake::headless the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 覚えを消した後や戻す途中で止まる @test(any_calls_keep_the_runtime_whole)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, DataLength, Number) -> Result<Result<(), WinError>, End>)]
pub fn virtual_free(ctx: &mut Ctx<'_, '_, Kernel32>, addr: Va, size: DataLength, kind: Number) -> Result<Result<(), WinError>, End> {
    let (win, env) = ctx.whole();
    win.virtual_free(env, addr, size, kind)
}

/// `VirtualQuery`。`addr` のページから、状態と権限が同じページの並びを答える。
///
/// # 契約
/// - 拒む: Windows と形の違う確保 (ヒープなど)、イメージの書き込めるページ、sake の境界の入口や
///   システムの範囲、または並びを読めなければ `End`
/// - 後: 0x7FFF_1000 から 0xFFFE_FFFF は WOW64 の上の半分の予約 (確保の先頭 0x7FFF_0000)。利用者の範囲の外の他は INVALID_PARAMETER。確保の中なら、そのページからの状態 (確定・予約) と
///   権限が同じ並び。どの確保にも無ければ、次のマッピングまでの空き (MEM_FREE、PAGE_NOACCESS) @test(sake::guests vquery::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 調べるためにプロセス全体を借りるだけで、確保の状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Result<BasicInfo, WinError>, End>)]
pub fn virtual_query(ctx: &mut Ctx<'_, '_, Kernel32>, addr: u32) -> Result<Result<BasicInfo, WinError>, End> {
    let (win, env) = ctx.whole();
    win.virtual_query(env, addr)
}

/// `VirtualAlloc`。成功すれば領域の中のアドレスを、失敗すれば `Err(エラー)` を返す。
///
/// # 契約
/// - 拒む: 扱わない種類か権限か範囲なら `End`
/// - 後: 無効な種類・権限・大きさは INVALID_PARAMETER。新しい領域なら予約して (求めれば確定して) その先頭。予約した領域の中の確定ならそのページを確定してその先頭。範囲が違えば INVALID_ADDRESS、資源が足りなければ NOT_ENOUGH_MEMORY @test(sake::headless the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 予約した後や確定を戻す途中で止まる @test(sake::gate any_calls_keep_the_runtime_whole)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, DataLength, Number, Protection) -> Result<Result<u32, WinError>, End>)]
pub fn virtual_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, addr: Va, size: DataLength, kind: Number, protect_value: Protection) -> Result<Result<u32, WinError>, End> {
    let (win, env) = ctx.whole();
    win.virtual_alloc(env, addr, size, kind, protect_value)
}

/// `VirtualProtect`。成功すれば、変える前の先頭のページの権限 (`PAGE_*`)。
///
/// # 契約
/// - 拒む: 扱わない権限か確保なら `End`
/// - 後: 無効な権限か大きさ 0 は INVALID_PARAMETER。範囲の全てのページが VirtualAlloc の領域の中で確定していれば権限を変えて前の権限。違えば INVALID_ADDRESS @test(sake::guests vquery::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 権限を変える途中で止まる @test(sake::guests vquery::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, DataLength, Protection) -> Result<Result<u32, (WinError, u32)>, End>)]
pub fn virtual_protect(ctx: &mut Ctx<'_, '_, Kernel32>, addr: Va, size: DataLength, protect_value: Protection) -> Result<Result<u32, (WinError, u32)>, End> {
    let (win, env) = ctx.whole();
    win.virtual_protect(env, addr, size, protect_value)
}

/// 番地 `addr` のページの見え方 (触れない)。
///
/// # 契約
/// - 拒む: マッピングが 32 ビットに収まらないか、`PAGE_*` に無い権限なら `End`
/// - 後: [`crate::win::Windows::look`] の答え @test(sake::guests othermem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 調べるためにプロセス全体を借りるだけで、確保の状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Look, End>)]
pub fn look(ctx: &mut Ctx<'_, '_, Kernel32>, addr: u32) -> Result<Look, End> {
    let (win, env) = ctx.whole();
    win.look(env, addr)
}

/// `addr` から `size` バイトが全て読めるか (触れない)。
///
/// # 契約
/// - 拒む: [`look`] の拒むもの
/// - 後: [`crate::win::Windows::readable`] の答え @test(sake::guests othermem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 調べるためにプロセス全体を借りるだけで、確保の状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, u32) -> Result<bool, End>)]
pub fn readable(ctx: &mut Ctx<'_, '_, Kernel32>, addr: Va, size: u32) -> Result<bool, End> {
    let (win, env) = ctx.whole();
    win.readable(env, addr.get(), size)
}

/// `addr` から `size` バイトのページを留める (`hold`) か、留めるのをやめる。
///
/// # 契約
/// - 拒む: 一度に留められる数を超えるか、留めていないページをやめるなら、何も変えずに偽
/// - 後: 範囲のページは全て留めたページ (`hold`) か、全て留めたページではない @test(sake::guests othermem::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, u32, bool) -> bool)]
pub fn hold_pages(ctx: &mut Ctx<'_, '_, Kernel32>, addr: Va, size: u32, hold: bool) -> bool {
    let (win, _) = ctx.whole();
    if hold { win.lock_pages(addr.get(), size) } else { win.unlock_pages(addr.get(), size) }
}

/// 利用者の範囲の確保の長さの和 (GlobalMemoryStatus の仮想の空き)。
///
/// # 契約
/// - 後: 記録した確保の長さの和 (32 ビットを超えれば u32::MAX) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
#[must_use]
pub fn allocated_bytes(ctx: &Ctx<'_, '_, Kernel32>) -> u32 {
    ctx.view().allocated_bytes()
}

/// 基底が `module` のモジュール (0 は実行ファイル) のパス。
#[must_use]
pub fn module_path<'a>(ctx: &'a Ctx<'_, '_, Kernel32>, module: u32) -> Option<&'a [u8]> {
    ctx.view().module_path(module)
}

/// プロセスに読み込まれているモジュールの基底の一覧 ([`Windows::module_bases`])。
pub fn module_bases(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str) -> Result<Vec<u32>, End> {
    let (win, env) = ctx.whole();
    win.module_bases(env, api)
}

/// 基底 `base` のモジュールのパスと参照の数 ([`Windows::module_entry`])。
#[must_use]
pub fn module_entry<'a>(ctx: &'a Ctx<'_, '_, Kernel32>, base: u32) -> Option<(&'a [u8], u32)> {
    ctx.view().module_entry(base)
}

/// ハンドル `module` の読み込んだ表の DLL の、Windows が覚えているパス ([`Windows::table_path`])。
#[must_use]
pub fn table_path<'a>(ctx: &'a Ctx<'_, '_, Kernel32>, module: u32) -> TablePath<'a> {
    ctx.view().table_path(module)
}

/// ExitProcess: Windows と同じく、他のスレッドを終わらせてから、DLL の初期化の関数と TLS の関数を
/// DLL_PROCESS_DETACH で呼び、`code` で終わる。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Requests, u32) -> Result<Reply, End>)]
pub fn exit_process(ctx: &mut Ctx<'_, '_, Kernel32>, requests: Requests<'_, '_>, code: u32) -> Result<Reply, End> {
    let thread = ctx.thread();
    requests.exit_process(ctx.whole(), thread, code)
}

/// スレッド `thread` の TLS の追加の欄を取り、スレッド環境から指す。取れなければ `Err(資源)`。
pub(super) fn expand_slots(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId) -> Result<Result<(), Resource>, End> {
    let (win, env) = ctx.whole();
    win.expand_slots(env, thread)
}

/// スレッド `thread` の TLS の番号 `index` の値を 0 にする。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ThreadId, u32) -> Result<(), End>)]
pub fn clear_slot(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId, index: u32) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.clear_slot(env, thread, index)
}

/// 呼んだスレッドのスタックの底と終わり。
///
/// # 契約
/// - 拒む: スレッドの状態が無いか、スレッド環境を読めなければ `End`
/// - 後: スタックの確保の先頭と、スレッド環境の StackBase。x64 のスレッドでは x64 のスタックのもの @test(sake::guests procthr::the_default_host_matches_windows) @test(sake::guests x64stack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読めない理由を覚える
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>) -> Result<(u32, u32), End>)]
pub fn stack_span(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<(u32, u32), End> {
    let thread = ctx.thread();
    let low = ctx.core().threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.stack.get();
    let (win, env) = ctx.whole();
    if win.is_wide() {
        return win.wide_stack_span(env, thread);
    }
    let (_, high) = win.stack_limits(env, thread)?;
    Ok((low, high))
}

/// スレッドを作り、`start(parameter)` から実行できる状態にする。スレッド ID を返す。実行ファイルに
/// TLS があれば、スレッドの TLS の内容を置く。知らせる関数 ([`crate::win::Windows::notices`]) があれば、
/// スレッドは知らせの入口から始まり、関数を `reason` で呼んでから `start` へ移る。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, u32, PageLen, TlsReason, Start) -> Result<Result<u32, Resource>, End>)]
pub fn spawn(ctx: &mut Ctx<'_, '_, Kernel32>, start: Va, parameter: u32, stack: PageLen, reason: TlsReason, begin: Start) -> Result<Result<u32, Resource>, End> {
    let (win, env) = ctx.whole();
    if win.is_wide() { win.spawn_wide(env, (start, Va::new(parameter)), stack, begin) } else { win.spawn(env, start, parameter, stack, reason, begin) }
}

/// 呼んだスレッドを `code` で終える。知らせる関数があれば DLL_THREAD_DETACH で呼んでから終わる。
///
/// # 契約
/// - 拒む: 知らせる関数の表を読めないか、カーネルがスレッドを終えられなければ失敗
/// - 後: 知らせる関数が無ければスレッドは終わり `Reply::Ended`。あれば最初の関数を呼ぶ `Reply::Call` (呼び終えたら終わる) @test(sake::guests tls::the_default_host_matches_windows) @test(sake::guests threadexit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 知らせる関数の表を読んだ後で、スレッドを終えられずに止まる
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Requests, u32) -> Result<Reply, End>)]
pub fn end_thread(ctx: &mut Ctx<'_, '_, Kernel32>, requests: Requests<'_, '_>, code: u32) -> Result<Reply, End> {
    let thread = ctx.thread();
    requests.end_thread(ctx.whole(), thread, code)
}


/// 見え方 `view` を置く ([`crate::win::Windows::map_view`])。
///
/// # 契約
/// - 拒む: [`crate::win::Windows::map_view`] の拒むもの
/// - 後: [`crate::win::Windows::map_view`] の答え @test(sake::guests filemap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 置く途中で止まる
///
/// 篩型で絞らない: 番地と位置はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, super::vm::View, u32, u32) -> Result<Result<u32, WinError>, End>)]
pub fn map_view(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, view: super::vm::View, len: u32, base: Va) -> Result<Result<u32, WinError>, End> {
    let (win, env) = ctx.whole();
    win.map_view(env, api, view, len, base.get())
}

/// `addr` から `size` バイトを見え方として書き出せるか ([`crate::win::Windows::view_flushes`])。
///
/// # 契約
/// - 後: [`crate::win::Windows::view_flushes`] の答え @test(sake::guests flushview::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32) -> bool)]
pub fn view_flushes(ctx: &mut Ctx<'_, '_, Kernel32>, addr: Va, size: u32) -> bool {
    ctx.whole().0.view_flushes(addr.get(), size)
}

/// `addr` を含む見え方を外す ([`crate::win::Windows::unmap_view`])。
///
/// # 契約
/// - 拒む: [`crate::win::Windows::unmap_view`] の拒むもの
/// - 後: [`crate::win::Windows::unmap_view`] の答え @test(sake::guests filemap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 外す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Result<(), WinError>, End>)]
pub fn unmap_view(ctx: &mut Ctx<'_, '_, Kernel32>, addr: u32) -> Result<Result<(), WinError>, End> {
    let (win, env) = ctx.whole();
    win.unmap_view(env, addr)
}

/// どの DLL の呼び出しからでも読む、システム全体のパイプの表 (待つハンドルがパイプの端のときの合図)。
///
/// # 契約
/// - 後: kernel32 のパイプの表 @test(sake::guests npasync::the_default_host_matches_windows)
pub(super) const fn pipes<'a, D: DllState>(ctx: &'a Ctx<'_, '_, D>) -> &'a super::pipe::Pipes {
    &ctx.view().own.kernel32.pipes
}

/// 呼んだスレッドの番号。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: 呼んだスレッドの番号 @test(sake::guests dupself::the_default_host_matches_windows)
pub fn current_thread_id(ctx: &Ctx<'_, '_, Kernel32>) -> Result<u32, End> {
    ctx.core().threads.get(&ctx.thread()).map(|thread| thread.id).ok_or(state("呼んだスレッドの状態が無い"))
}

/// 終わっていないスレッドの数。
///
/// # 契約
/// - 後: このプロセスのスレッドの数 @test(sake::guests termthread::the_default_host_matches_windows)
#[must_use]
pub fn thread_count(ctx: &Ctx<'_, '_, Kernel32>) -> usize {
    ctx.core().threads.len()
}

/// 止まっているスレッド `thread` の、デバッガから見えるレジスタ。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: 止まった所のレジスタ @test(sake::guests suspend::the_default_host_matches_windows)
pub fn seen_registers(ctx: &Ctx<'_, '_, Kernel32>, thread: ThreadId) -> Result<sake_cpu::Cpu, End> {
    ctx.core().threads.get(&thread).map(ThreadState::seen).ok_or(state("スレッドの状態が無い"))
}

/// プロセスの時刻と使った時間。
///
/// # 契約
/// - 後: このプロセスの記録の時間 @test(sake::guests procthr::the_default_host_matches_windows)
#[must_use]
pub const fn process_life(ctx: &Ctx<'_, '_, Kernel32>) -> Lifespan {
    ctx.core().records.process_life()
}

/// 番号 `id` のスレッドの時刻と使った時間。
///
/// # 契約
/// - 後: スレッドの記録の時間。記録が無ければ `None` @test(sake::guests procthr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (引くだけ)
#[must_use]
pub fn thread_life(ctx: &Ctx<'_, '_, Kernel32>, id: u32) -> Option<Lifespan> {
    ctx.core().records.life(id)
}

/// 番号 `id` のスレッドの説明。
///
/// # 契約
/// - 後: 最後に [`describe_thread`] で置いた説明。記録が無ければ `None` @test(sake::guests threadname::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (引くだけ)
#[must_use]
pub fn thread_description<'a>(ctx: &'a Ctx<'_, '_, Kernel32>, id: u32) -> Option<&'a [u16]> {
    ctx.core().records.description(id)
}

/// 番号 `id` のスレッドの説明を `units` にする。
///
/// # 契約
/// - 拒む: 記録が無ければ `None`
/// - 後: 説明は `units` @test(sake::guests threadname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (引くだけ)
pub fn describe_thread(ctx: &mut Ctx<'_, '_, Kernel32>, id: u32, units: Vec<u16>) -> Option<()> {
    ctx.parts().1.records.describe(id, units)
}

/// 番号 `id` のスレッドを指すハンドルを一つ数える。
///
/// # 契約
/// - 拒む: 記録が無ければ `None`
/// - 後: 指すハンドルの数が一つ増える @test(sake::guests dupself::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (引くだけ)
pub fn count_thread_handle(ctx: &mut Ctx<'_, '_, Kernel32>, id: u32) -> Option<()> {
    ctx.parts().1.records.open_handle(id)
}

/// 言語の名前の表を読む。初めてなら真。
///
/// # 契約
/// - 後: プロセスで初めての呼び出しだけが真 @test(sake::guests verlangfirst::the_default_host_matches_windows)
/// - 変える: ctx
pub fn load_language_names<D: DllState>(ctx: &mut Ctx<'_, '_, D>) -> bool {
    let core = ctx.parts().1;
    let first = !core.language_names_loaded;
    core.language_names_loaded = true;
    first
}

/// スレッド `thread` の番号。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: そのスレッドの番号 @test(sake::guests idealproc::the_default_host_matches_windows)
pub fn id_of(ctx: &Ctx<'_, '_, Kernel32>, thread: ThreadId) -> Result<u32, End> {
    ctx.core().threads.get(&thread).map(|state| state.id).ok_or(state("スレッドの状態が無い"))
}

/// 番号 `id` のスレッドが、このプロセスで終わっていないか。
///
/// # 契約
/// - 後: このプロセスの終わっていないスレッドの番号なら真 @test(sake::guests procthr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (探すだけ)
#[must_use]
pub fn own_thread(ctx: &Ctx<'_, '_, Kernel32>, id: u32) -> bool {
    ctx.core().threads.values().any(|thread| thread.id == id)
}

/// 終わっていないスレッドの全て。
///
/// # 契約
/// - 後: このプロセスのスレッド @test(sake::guests tls::the_default_host_matches_windows)
#[must_use]
pub fn threads(ctx: &Ctx<'_, '_, Kernel32>) -> Vec<ThreadId> {
    ctx.core().threads.keys().copied().collect()
}

/// 呼んだスレッドのスレッド環境の番地。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: 呼んだスレッドの TEB の番地 @test(sake::guests fiber::the_default_host_matches_windows)
pub fn teb(ctx: &Ctx<'_, '_, Kernel32>) -> Result<Va, End> {
    ctx.core().threads.get(&ctx.thread()).map(|state| state.teb).ok_or(state("スレッドの状態が無い"))
}

/// まだ走っていないスレッド `thread` を、積まれた手続きを先に呼ぶ入口から始める。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: 走り始めていなければ入口から始まる @test(sake::guests apcwait::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
pub fn begin_at_gate(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId) -> Result<(), End> {
    ctx.parts().1.threads.get_mut(&thread).ok_or(state("手続きを積むスレッドの状態が無い"))?.begin_at_gate();
    Ok(())
}

/// スレッドの記録。
#[must_use]
pub const fn records<'a>(ctx: &'a Ctx<'_, '_, Kernel32>) -> &'a crate::win::records::Records<ThreadId, ObjectId> {
    &ctx.core().records
}

/// 書き換えるスレッドの記録。
pub fn records_mut<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut crate::win::records::Records<ThreadId, ObjectId> {
    &mut ctx.parts().1.records
}

/// 読み込んだゲストの DLL。
#[must_use]
pub const fn modules<'a>(ctx: &'a Ctx<'_, '_, Kernel32>) -> &'a Vec<crate::win::modules::Module> {
    &ctx.core().modules
}

/// 書き換える読み込んだゲストの DLL。
pub fn modules_mut<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut Vec<crate::win::modules::Module> {
    &mut ctx.parts().1.modules
}

/// 重なった入出力で開いたファイル。
#[must_use]
pub const fn async_files<'a>(ctx: &'a Ctx<'_, '_, Kernel32>) -> &'a BTreeMap<crate::svc::files::FileKey, crate::win::kernel32::overlapped::AsyncFile> {
    &ctx.core().asyncs
}

/// 書き換える重なった入出力で開いたファイル。
pub fn async_files_mut<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut BTreeMap<crate::svc::files::FileKey, crate::win::kernel32::overlapped::AsyncFile> {
    &mut ctx.parts().1.asyncs
}

/// ディレクトリの変化の通知。
#[must_use]
pub const fn watches<'a>(ctx: &'a Ctx<'_, '_, Kernel32>) -> &'a crate::svc::watches::Watches {
    &ctx.core().watches
}

/// 書き換えるディレクトリの変化の通知。
pub fn watches_mut<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut crate::svc::watches::Watches {
    &mut ctx.parts().1.watches
}

/// 時計の周期の表。
pub fn cycles_mut<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut crate::win::kernel32::cycles::Cycles {
    &mut ctx.parts().1.cycles
}
