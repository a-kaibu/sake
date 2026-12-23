//! kernel32 がプロセス全体に頼むこと。kernel32 の処理の関数が自分の状態 ([`super::Kernel32`]) と
//! プロセスの核の外 (仮想メモリ・スレッド・モジュール・境界の入口など、プロセス全体の操作) へ手を伸ばすのは、
//! ここの関数を通すときだけ (規則 ctx-needs)。

use kome::{ObjectId, Resource, ThreadId};

use crate::end::End;
use crate::guest::{PageLen, Va};
use crate::win::ctx::Ctx;
use crate::win::kernel32::vm::Origin;
use crate::pe::Symbol;
use crate::win::error::WinError;
use crate::win::kernel32::vm::BasicInfo;
use crate::win::kernel32::vm::look::Look;
use crate::win::word::Word;
use crate::win::{GateTarget, Reply, Start, TlsReason, state};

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
pub(super) const fn word(ctx: &Ctx<'_, '_, Kernel32>) -> Word {
    ctx.view().word()
}

/// 実行ファイルのファイルの名前 (パスの最後の部分)。
///
/// # 契約
/// - 後: 実行ファイルのパスの最後の部分
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn exe_file_name<'a>(ctx: &'a Ctx<'_, '_, Kernel32>) -> &'a str {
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
#[flux_rs::spec(fn(&Ctx<Kernel32>, u32) -> bool)]
pub(super) fn foreign_thread(ctx: &Ctx<'_, '_, Kernel32>, id: u32) -> bool {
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
#[flux_rs::spec(fn(&Ctx<Kernel32>) -> u64)]
pub(super) const fn busy_nanos(ctx: &Ctx<'_, '_, Kernel32>) -> u64 {
    ctx.view().busy_nanos()
}

/// 終わっていないプロセスの、プロセス ID の順の一覧。
///
/// # 契約
/// - 後: 終わっていないプロセスを一つずつ、プロセス ID の順に @test(sake::guests childsnap::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn running_processes<'a>(ctx: &'a Ctx<'_, '_, Kernel32>) -> Vec<super::process::Member<'a>> {
    ctx.view().running_processes()
}

/// # 契約
/// - 後: ゲストの DLL (C のランタイムか、KnownDLLs でない名前) で、中身があるか既に読み込んだか
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn beside_exe(ctx: &Ctx<'_, '_, Kernel32>, module: &str) -> bool {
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
pub(super) fn table_handle(ctx: &mut Ctx<'_, '_, Kernel32>, stem: &str) -> Result<Option<u32>, End> {
    let (win, env) = ctx.whole();
    win.table_handle(env, stem)
}

/// DLL `stem` が、読み込んだ表の DLL か動作と一緒に読み込まれているか。
///
/// # 契約
/// - 後: [`crate::win::Windows::companion`] の答え @test(sake::guests procmods::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn companion(ctx: &Ctx<'_, '_, Kernel32>, stem: &str) -> bool {
    ctx.view().companion(stem)
}

/// 表の DLL `stem` を名前で読み込むと最後のエラーに書かれる値 (読み込んだと数える前に尋ねる)。
///
/// # 契約
/// - 拒む: [`crate::win::Windows::left_by_load`] の拒むもの
/// - 後: 書く値、変えないなら `None` @test(sake::guests loadpairs::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn left_by_load(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, stem: &str) -> Result<Option<WinError>, End> {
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
#[flux_rs::spec(fn(&Ctx<Kernel32>, u32) -> Option<String>)]
pub(super) fn table_named(ctx: &Ctx<'_, '_, Kernel32>, base: u32) -> Option<String> {
    ctx.view().table_named(base)
}

/// 表の DLL `stem` をプロセスが放した。読み込んでいる間だけ続く状態を捨てる。
///
/// # 契約
/// - 後: opengl32 なら、選んだ画素の形式と文脈が無い。他の DLL は何も変えない @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn unload_table(ctx: &mut Ctx<'_, '_, Kernel32>, stem: &str) {
    if stem == crate::win::api::Dll::Opengl32.name() {
        ctx.whole().0.opengl32.unload();
    }
}

/// 表の DLL `stem` が、読み込まれているか、読み込まれた DLL や動作と一緒に読み込まれているか。
///
/// # 契約
/// - 後: [`crate::win::Windows::table_present`] の答え @test(sake::guests dwmods::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str) -> bool)]
pub(super) fn table_present(ctx: &Ctx<'_, '_, Kernel32>, stem: &str) -> bool {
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
pub(super) fn find_image_export(ctx: &mut Ctx<'_, '_, Kernel32>, symbol: &Symbol) -> Result<Option<u32>, End> {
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
pub(super) fn find_export(ctx: &mut Ctx<'_, '_, Kernel32>, module: &str, symbol: &Symbol) -> Result<Option<u32>, End> {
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
pub(super) fn guest_entry(ctx: &mut Ctx<'_, '_, Kernel32>, module: &str, symbol: &Symbol) -> Result<Option<u32>, End> {
    ctx.whole().0.guest_entry(module, symbol)
}

/// 境界の入口 `target` のアドレス (無ければ新しい入口を作る)。入口が尽きたら `None`。
///
/// # 契約
/// - 拒む: 入口が境界の範囲を超えれば `None`
/// - 後: `target` の入口 (無ければ足す) のアドレス
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい入口を足した後で範囲を超えると分かる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, GateTarget) -> Option<u32>)]
pub(super) fn gate_address(ctx: &mut Ctx<'_, '_, Kernel32>, target: GateTarget) -> Option<u32> {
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
pub(super) fn allocate(ctx: &mut Ctx<'_, '_, Kernel32>, len: PageLen, origin: Origin) -> Result<Result<Va, Resource>, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32, Origin) -> Result<Result<Va, Resource>, End>)]
pub(super) fn reserve_committing(ctx: &mut Ctx<'_, '_, Kernel32>, len: u32, commit: u32, origin: Origin) -> Result<Result<Va, Resource>, End> {
    let (win, env) = ctx.whole();
    win.reserve_committing(env, len, commit, origin)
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
///
/// # 契約
/// - 拒む: 記録の無い先頭、または外せなければ `End`
/// - 後: 記録を消し、プロセスが生きていればマッピングを外す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記録を消した後で外せずに止まる
pub(super) fn release(ctx: &mut Ctx<'_, '_, Kernel32>, base: Va) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.release(env, base)
}

/// 呼んだスレッドがローダの錠に入る ([`crate::win::Windows::loader_enter`])。待つなら、空いてから同じ関数を初めからやり直す。
///
/// # 契約
/// - 拒む: [`crate::win::Windows::loader_enter`] の拒むもの
/// - 後: 入れば `None`、待つならスレッドを止める答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を作った後で止まる
pub(super) fn loader_enter(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<Option<Reply>, End> {
    let thread = ctx.thread();
    let (win, env) = ctx.whole();
    win.loader_enter(env, thread, crate::win::LoaderResume::Entry)
}

/// 呼んだスレッドがローダの錠から出る ([`crate::win::Windows::loader_leave`])。
///
/// # 契約
/// - 拒む: [`crate::win::Windows::loader_leave`] の拒むもの
/// - 後: 深さを一つ減らし、空けば待つスレッドの一つを起こす
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 空けた後で止まる
pub(super) fn loader_leave(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<(), End> {
    let thread = ctx.thread();
    let (win, env) = ctx.whole();
    win.loader_leave(env, thread)
}

/// 読んだゲストの DLL を置く ([`crate::win::Windows::place_plugs`])。
///
/// # 契約
/// - 拒む: [`crate::win::Windows::place_plugs`] の拒むもの
/// - 後: 新しく置いた DLL の名前 (初期化の順)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 置く途中で止まる
pub(super) fn place_plugs(ctx: &mut Ctx<'_, '_, Kernel32>, root: &str, found: std::collections::BTreeMap<String, crate::win::modules::Plug>, altered: bool) -> Result<Vec<String>, End> {
    let (win, env) = ctx.whole();
    win.place_plugs(env, root, found, altered)
}

/// 置いたゲストの DLL を外す ([`crate::win::Windows::remove_plug`])。
///
/// # 契約
/// - 拒む: [`crate::win::Windows::remove_plug`] の拒むもの
/// - 後: `name` の DLL は読み込んでいない
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 外す途中で止まる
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
pub(super) fn module_named(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: &str) -> Result<Option<u32>, End> {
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
pub(super) fn module_reply(ctx: &mut Ctx<'_, '_, Kernel32>, found: Option<u32>) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32, u32) -> Result<Result<(), WinError>, End>)]
pub(super) fn virtual_free(ctx: &mut Ctx<'_, '_, Kernel32>, addr: u32, size: u32, kind: u32) -> Result<Result<(), WinError>, End> {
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
pub(super) fn virtual_query(ctx: &mut Ctx<'_, '_, Kernel32>, addr: u32) -> Result<Result<BasicInfo, WinError>, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32, u32, u32) -> Result<Result<u32, WinError>, End>)]
pub(super) fn virtual_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, addr: u32, size: u32, kind: u32, protect_value: u32) -> Result<Result<u32, WinError>, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32, u32) -> Result<Result<u32, (WinError, u32)>, End>)]
pub(super) fn virtual_protect(ctx: &mut Ctx<'_, '_, Kernel32>, addr: u32, size: u32, protect_value: u32) -> Result<Result<u32, (WinError, u32)>, End> {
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
pub(super) fn look(ctx: &mut Ctx<'_, '_, Kernel32>, addr: u32) -> Result<Look, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32) -> Result<bool, End>)]
pub(super) fn readable(ctx: &mut Ctx<'_, '_, Kernel32>, addr: u32, size: u32) -> Result<bool, End> {
    let (win, env) = ctx.whole();
    win.readable(env, addr, size)
}

/// `addr` から `size` バイトのページを留める (`hold`) か、留めるのをやめる。
///
/// # 契約
/// - 拒む: 一度に留められる数を超えるか、留めていないページをやめるなら、何も変えずに偽
/// - 後: 範囲のページは全て留めたページ (`hold`) か、全て留めたページではない @test(sake::guests othermem::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32, bool) -> bool)]
pub(super) fn hold_pages(ctx: &mut Ctx<'_, '_, Kernel32>, addr: u32, size: u32, hold: bool) -> bool {
    let (win, _) = ctx.whole();
    if hold { win.lock_pages(addr, size) } else { win.unlock_pages(addr, size) }
}

/// 利用者の範囲の確保の長さの和 (GlobalMemoryStatus の仮想の空き)。
///
/// # 契約
/// - 後: 記録した確保の長さの和 (32 ビットを超えれば u32::MAX) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>) -> u32)]
pub(super) fn allocated_bytes(ctx: &Ctx<'_, '_, Kernel32>) -> u32 {
    ctx.view().allocated_bytes()
}

/// 基底が `module` のモジュール (0 は実行ファイル) のパス。
///
/// # 契約
/// - 拒む: 基底が `module` の読み込んだモジュールが無ければ `None`
/// - 後: 0 か実行ファイルの基底なら実行ファイルのパスの ANSI のバイト、そうでなければそのモジュールのパス (ASCII) のバイト
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&Ctx<Kernel32>, u32) -> Option<&[u8]>)]
pub(super) fn module_path<'a>(ctx: &'a Ctx<'_, '_, Kernel32>, module: u32) -> Option<&'a [u8]> {
    ctx.view().module_path(module)
}

/// ハンドル `module` の読み込んだ表の DLL の、Windows が覚えているパス ([`Windows::table_path`])。
///
/// # 契約
/// - 拒む: なし
/// - 後: [`Windows::table_path`] と同じ
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&Ctx<Kernel32>, u32) -> TablePath)]
pub(super) fn table_path<'a>(ctx: &'a Ctx<'_, '_, Kernel32>, module: u32) -> TablePath<'a> {
    ctx.view().table_path(module)
}

/// ExitProcess: Windows と同じく、他のスレッドを終わらせてから、DLL の初期化の関数と TLS の関数を
/// DLL_PROCESS_DETACH で呼び、`code` で終わる。
///
/// # 契約
/// - 拒む: 知らせる関数を読めない、またはスレッドかプロセスを終えられなければ `End`
/// - 後: 知らせる関数が無ければ `code` で終える。あれば他のスレッドを終わらせてから、DLL_PROCESS_DETACH で知らせ始める
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 他のスレッドを終わらせた後で止まる
/// - 順序: 他のスレッドを終わらせてから知らせる
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ThreadId, u32) -> Result<Reply, End>)]
pub(super) fn exit_process(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId, code: u32) -> Result<Reply, End> {
    let (win, env) = ctx.whole();
    win.exit_process(env, thread, code)
}

/// スレッド `thread` の TLS の追加の欄を取り、スレッド環境から指す。取れなければ `Err(資源)`。
///
/// # 契約
/// - 前: まだ追加の欄が無い @caller
/// - 拒む: スレッドの状態が無いか、スレッド環境へ書けなければ `End`。追加の欄を取れなければ `Ok(Err(資源))` で何も変えない
/// - 後: スレッド環境の TlsExpansionSlots が新しい欄を指す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 追加の欄を取った後で止まる
pub(super) fn expand_slots(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId) -> Result<Result<(), Resource>, End> {
    let (win, env) = ctx.whole();
    win.expand_slots(env, thread)
}

/// スレッド `thread` の TLS の番号 `index` の値を 0 にする。
///
/// # 契約
/// - 拒む: スレッドの状態が無い、番号が範囲の外、または欄へ書けなければ `End`
/// - 後: そのスレッドの番号の値は 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (範囲の外は断る)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ThreadId, u32) -> Result<(), End>)]
pub(super) fn clear_slot(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId, index: u32) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.clear_slot(env, thread, index)
}

/// 呼んだスレッドのスタックの底と終わり。
///
/// # 契約
/// - 拒む: スレッドの状態が無いか、スレッド環境を読めなければ `End`
/// - 後: スタックの確保の先頭と、スレッド環境の StackBase @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読めない理由を覚える
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>) -> Result<(u32, u32), End>)]
pub(super) fn stack_span(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<(u32, u32), End> {
    let thread = ctx.thread();
    let low = ctx.core().threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.stack.get();
    let (win, env) = ctx.whole();
    let (_, high) = win.stack_limits(env, thread)?;
    Ok((low, high))
}

/// スレッドを作り、`start(parameter)` から実行できる状態にする。スレッド ID を返す。実行ファイルに
/// TLS があれば、スレッドの TLS の内容を置く。知らせる関数 ([`crate::win::Windows::notices`]) があれば、
/// スレッドは知らせの入口から始まり、関数を `reason` で呼んでから `start` へ移る。
///
/// # 契約
/// - 拒む: 資源の上限でない kome の失敗、作りかけを戻せない、またはスタックやスレッド環境を書けなければ `End`。資源が足りなければ `Ok(Err(資源))` で、作りかけを戻す
/// - 後: スタック、スレッド環境 (と TLS) を置き、`start(parameter)` から (知らせる関数があれば知らせの入口から) 実行できるスレッドを作って、その ID を返す。`begin` が `Start::Suspended` なら停止要求を一つ持って始まる
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作りかけを戻す途中か、スタックを書いた後で止まる
/// - 順序: 領域、通知の資源、スレッドの順に作り、足りなければ逆の順に戻す
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, u32, PageLen, TlsReason, Start) -> Result<Result<u32, Resource>, End>)]
pub(super) fn spawn(ctx: &mut Ctx<'_, '_, Kernel32>, start: Va, parameter: u32, stack: PageLen, reason: TlsReason, begin: Start) -> Result<Result<u32, Resource>, End> {
    let (win, env) = ctx.whole();
    if win.is_wide() { win.spawn_wide(env, (start, Va::new(parameter)), stack, begin) } else { win.spawn(env, start, parameter, stack, reason, begin) }
}

/// スレッドを `code` で終える。知らせる関数があれば DLL_THREAD_DETACH で呼んでから終わる。
///
/// # 契約
/// - 前: `thread` は動いているスレッド @caller
/// - 拒む: 知らせる関数の表を読めないか、カーネルがスレッドを終えられなければ失敗
/// - 後: 知らせる関数が無ければスレッドは終わり `Reply::Ended`。あれば最初の関数を呼ぶ `Reply::Call` (呼び終えたら終わる) @test(sake::guests tls::the_default_host_matches_windows) @test(sake::guests threadexit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 知らせる関数の表を読んだ後で、スレッドを終えられずに止まる
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ThreadId, u32) -> Result<Reply, End>)]
pub(super) fn end_thread(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId, code: u32) -> Result<Reply, End> {
    let (win, env) = ctx.whole();
    win.end_thread(env, thread, code)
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
pub(super) fn map_view(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, view: super::vm::View, len: u32, base: u32) -> Result<Result<u32, WinError>, End> {
    let (win, env) = ctx.whole();
    win.map_view(env, api, view, len, base)
}

/// `addr` から `size` バイトを見え方として書き出せるか ([`crate::win::Windows::view_flushes`])。
///
/// # 契約
/// - 後: [`crate::win::Windows::view_flushes`] の答え @test(sake::guests flushview::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32) -> bool)]
pub(super) fn view_flushes(ctx: &mut Ctx<'_, '_, Kernel32>, addr: u32, size: u32) -> bool {
    ctx.whole().0.view_flushes(addr, size)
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
pub(super) fn unmap_view(ctx: &mut Ctx<'_, '_, Kernel32>, addr: u32) -> Result<Result<(), WinError>, End> {
    let (win, env) = ctx.whole();
    win.unmap_view(env, addr)
}

/// 実行ファイルの manifest がコモンコントロール版 6 を求めるか (comctl32 が別の版になる)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 上の答え @test(sake::guests flatsb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — manifest を読む途中で止まる
pub(super) fn common_controls_6(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<bool, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::comctl32::flat::is_version6(&mut Ctx::new(win, env, at))
}
