//! kernel32・ole32・プロセスの核に頼む所。

use kome::IoOutcome;
use sake::end::End;
use sake::host::HostPath;
use sake::win::kernel32::file::{Started, Unstarted, Writers};
use sake_winapi::encoding::Encoding;
use sake_kernel32::folders::Named;
use sake::win::ctx::Ctx;
use sake::win::abi::{self, Guest};
use sake_kernel32::global;
use sake::win::kernel32::manifest::CommonControls;
use sake::win::ole32::{Ole32, dragdrop::Endpoints};
use sake_ole32::flow;
use crate::User;

/// 大域のアトムの表 (kernel32) に名前を足す。
///
/// # 契約
/// - 後: 名前のアトム (あれば参照を一つ増やす)。番号か参照の数が尽きれば `None` @test(sake::translated guest::atoms::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &[u16]) -> Option<u16>)]
pub(crate) fn add_atom(ctx: &mut Ctx<'_, '_, User>, name: &[u16]) -> Option<u16> {
    ctx.whole().0.atoms_mut().add(name)
}

/// ole32 の状態のドラッグして落とす先の記録を `run` に渡す。二つ目の値は呼んだスレッドが COM を初期化しているか。
///
/// # 契約
/// - 後: `run` の答え @test(sake::guests dragdrop::the_default_host_matches_windows)
pub(crate) fn endpoints<T>(ctx: &mut Ctx<'_, '_, User>, run: impl FnOnce(&mut Endpoints, bool) -> T) -> T {
    let thread = ctx.thread();
    let mut ole = ctx.base::<Ole32>();
    let ole = ole.dll_mut();
    let initialized = ole.co_init.initialized(thread);
    run(&mut ole.drops, initialized)
}

/// 大域のアトムの表 (kernel32) で名前を探す。
///
/// # 契約
/// - 拒む: 無ければ `None`
/// - 後: 名前のアトム @test(sake::translated guest::atoms::the_translated_run_matches_windows)
pub(crate) fn find_atom(ctx: &Ctx<'_, '_, User>, name: &[u16]) -> Option<u16> {
    ctx.view().atoms().find(name)
}

/// 大域のアトムの表 (kernel32) のアトムの参照を一つ減らす。
///
/// # 契約
/// - 後: 参照が減る。0 になれば消える @test(sake::translated guest::atoms::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, u16))]
pub(crate) fn delete_atom(ctx: &mut Ctx<'_, '_, User>, atom: u16) {
    ctx.whole().0.atoms_mut().delete(atom);
}

/// 壊したウィンドウのプロパティの、名前で付けたものの大域のアトムを放し ([`crate::props::release_props`])、ドラッグして落とす先の
/// 記録を Release せずに捨てる。
///
/// # 契約
/// - 後: 名前で付けたプロパティごとに、そのアトムの参照の数を一つ減らす @test(sake::translated guest::atoms::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &[sake_user32_core::props::Prop]))]
pub(crate) fn release_props(ctx: &mut Ctx<'_, '_, User>, props: &[sake_user32_core::props::Prop]) {
    if let Some(atom) = ctx.view().atoms().find(&crate::dragdrop::ENDPOINT.encode_utf16().collect::<Vec<u16>>()) {
        for prop in props.iter().filter(|prop| prop.atom == atom) {
            endpoints(ctx, |held, _| held.close(prop.data));
        }
    }
    crate::props::release_props(ctx.whole().0.atoms_mut(), props);
}

/// 互換層の関数 `name` (DLL `dll` の表の行) の境界の入口のアドレス (無ければ作る)。
///
/// # 契約
/// - 拒む: 表に無い関数か、入口が尽きれば `End`
/// - 後: その関数の入口のアドレス (同じ関数は同じ入口) @test(sake::guests dialog::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 新しい入口を足した後で範囲を超えると分かる
#[flux_rs::spec(fn(&mut Ctx<User>, sake::win::api::Dll, &str) -> Result<u32, End>)]
pub(crate) fn api_gate(ctx: &mut Ctx<'_, '_, User>, dll: sake::win::api::Dll, name: &str) -> Result<u32, End> {
    ctx.whole().0.api_gate(dll, name)
}

/// comctl32 を読み込んだか (import したか LoadLibrary で読んだ。msctls_progress32 などのクラスはその時に登録される)。
///
/// # 契約
/// - 後: comctl32 を import したか読み込んでいれば真 @test(sake::guests dialog::the_default_host_matches_windows)
pub(crate) fn comctl32_loaded(ctx: &Ctx<'_, '_, User>) -> bool {
    table_loaded(ctx, "comctl32")
}

/// 表の DLL `stem` を import したか読み込んだままか ([`sake::win::Windows::table_loaded`])。
///
/// # 契約
/// - 後: [`sake::win::Windows::table_loaded`] と同じ @test(sake::guests richedit::the_default_host_matches_windows)
pub(crate) fn table_loaded(ctx: &Ctx<'_, '_, User>, stem: &str) -> bool {
    ctx.view().table_loaded(stem)
}

/// 流れ `stream` の、位置から終わりまでのバイト (ole32 の流れの表)。
///
/// # 契約
/// - 拒む: ole32 の [`flow::rest`] の拒むものは `End`
/// - 後: CreateStreamOnHGlobal の流れなら位置から終わりまでのバイトで、位置は終わりへ進む。他は None @test(sake::webpage the_page_follows_its_window)
/// - 失敗: 変えうる ctx — [`flow::rest`] に従う
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Option<Vec<u8>>, End>)]
pub(crate) fn rest_of_stream(ctx: &mut Ctx<'_, '_, User>, api: &'static str, stream: u32) -> Result<Option<Vec<u8>>, End> {
    flow::rest(&mut ctx.base(), api, stream)
}

/// Global のブロック `handle` の中身の場所とバイト (kernel32 のブロックの表)。
///
/// # 契約
/// - 拒む: Global のブロックでない手、捨てたブロックは `Unsupported`。読めなければ内部の不変条件の違反 (ヒープのブロックは読める)
/// - 後: 中身の場所と、頼まれた大きさの全てのバイト @test(sake::guests clipboard::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<(u32, Vec<u8>), End>)]
pub(crate) fn global_bytes(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: u32) -> Result<(u32, Vec<u8>), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    let mut kernel = Ctx::new(win, env, at);
    let (start, size) = global::block_contents(&mut kernel, api, handle)?;
    let len = usize::try_from(size).map_err(|_| sake::win::state("ブロックの大きさ"))?;
    let bytes = abi::read_vec(kernel.process(), kernel.env(), sake::guest::Va::new(start), len).or_fault()?.map_err(|_| sake::win::state("Global のブロックを読めない"))?;
    Ok((start, bytes))
}

/// Global のブロック `handle` が動かせるブロックか。
///
/// # 契約
/// - 拒む: Global のブロックでない手は `Unsupported`
/// - 後: GMEM_MOVEABLE で取ったブロックなら真 @test(sake::guests clipboard::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、ブロックの表は変えない
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<bool, End>)]
pub(crate) fn global_moveable(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: u32) -> Result<bool, End> {
    global::is_moveable(&mut ctx.base(), api, handle)
}

/// `len` バイトの動かせる Global のブロックを取る。
///
/// # 契約
/// - 拒む: ヒープを足す途中で止まれば `End`
/// - 後: 手と中身の場所。取れなければ `None` @test(sake::guests clipboard2::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, usize) -> Result<Option<(u32, u32)>, End>)]
pub(crate) fn alloc_global(ctx: &mut Ctx<'_, '_, User>, api: &'static str, len: usize) -> Result<Option<(u32, u32)>, End> {
    let Ok(size) = u32::try_from(len) else { return Ok(None) };
    global::alloc_moveable(&mut ctx.base(), api, size)
}

/// Global のブロック `handle` を GlobalFree と同じく解放する。
///
/// # 契約
/// - 拒む: Global のブロックでない手 (ゲストがもう解放した) は `Unsupported`
/// - 後: ブロックを解放した。最後のエラーは変えない @test(sake::guests clipboard::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<(), End>)]
pub(crate) fn free_global(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: u32) -> Result<(), End> {
    global::free_block(&mut ctx.base(), api, handle)
}

/// 文字列 `first` と `second` の、一覧の並びの順 (kernel32 の lstrcmpiA と同じ、大文字と小文字を区別しない比べ方)。
///
/// # 契約
/// - 拒む: 並びの順を測っていないバイトがあれば `None`
/// - 後: kernel32 の並びの順 @test(sake::guests dxmenu::the_default_host_matches_windows)
pub(crate) fn text_order(first: &[u8], second: &[u8], code_page: sake::run::CodePage) -> Option<core::cmp::Ordering> {
    sake_kernel32::sortkey::text_order(first, second, code_page)
}

/// カーソルのファイルの名前の引数 `name` (既定の ANSI コードページ) を、kernel32 の今のディレクトリから記憶域の道筋にする。
///
/// # 契約
/// - 拒む: kernel32 の `read_path_in` の拒む名前、ゲストへ誤りを返す名前 (Windows で測っていない) なら `End`
/// - 後: 道筋。読めない名前は呼び出し元のスレッドの access violation の答え @test(sake::guests curfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 名前を読む途中の kome の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, Encoding) -> Result<Result<HostPath, sake::win::Reply>, End>)]
pub(crate) fn cursor_path(ctx: &mut Ctx<'_, '_, User>, api: &'static str, name: u32, chars: Encoding) -> Result<Result<HostPath, sake::win::Reply>, End> {
    match sake_kernel32::folders::read_path_in(&mut ctx.base(), api, name, chars)? {
        Named::Path(path) => Ok(Ok(path)),
        Named::Raise(reply) => Ok(Err(reply)),
        Named::Fail(_) => Err(sake::win::api::unsupported(api, crate::cases::User32Case::UnmeasuredCursorFileName))}
}

/// 道筋 `path` のカーソルのファイル全体の読み込みを始める (kernel32 の [`read_whole`](sake::win::kernel32::file::read_whole))。
///
/// # 契約
/// - 拒む: kernel32 の `read_whole` の拒むものなら `End`
/// - 後: kernel32 の `read_whole` の答え @test(sake::guests curfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 開いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, &HostPath) -> Result<Result<Started, Unstarted>, End>)]
pub(crate) fn read_cursor_file(ctx: &mut Ctx<'_, '_, User>, path: &HostPath) -> Result<Result<Started, Unstarted>, End> {
    sake::win::kernel32::file::read_whole(ctx, path, Writers::Refused)
}

/// 全体を読んだカーソルのファイルの要求の終端から読んだバイト (kernel32 の
/// [`whole_bytes`](sake::win::kernel32::file::whole_bytes))。
///
/// # 契約
/// - 拒む: kernel32 の `whole_bytes` の拒むものなら `End`
/// - 後: kernel32 の `whole_bytes` の答え (`expected` はファイルの表の長さ) @test(sake::guests curfile::the_default_host_matches_windows)
pub(crate) fn whole_cursor_bytes(outcome: IoOutcome, expected: u64, data: &[u8]) -> Result<Option<&[u8]>, End> {
    sake::win::kernel32::file::whole_bytes(outcome, expected, data)
}

/// 実行ファイルの manifest の求めるコモンコントロール (kernel32)。
///
/// # 契約
/// - 拒む: manifest を読めなければ `End`
/// - 後: kernel32 の読んだ答え @test(sake::guests stdctl::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — manifest を読むために借りる
pub(crate) fn wanted_controls(ctx: &mut Ctx<'_, '_, User>) -> Result<CommonControls, End> {
    sake_kernel32::manifest::common_controls(&mut ctx.base())
}
