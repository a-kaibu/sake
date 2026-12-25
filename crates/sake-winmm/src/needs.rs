//! winmm が他の DLL とプロセス全体に頼むこと。winmm の処理の関数が自分の状態 ([`super::Winmm`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use std::rc::Rc;

use kome::{Deadline, Interruptible, ObjectId, ThreadId, WaitMode, WaitStart};
use sake_mpeg1::Frame;

use sake::end::{End, or_limit};
use sake::win::ctx::Ctx;
use sake::win::args::Hwnd;
use sake::win::user32::{Message, TickCount};
use sake::guest::{PageLen, Va};
use sake::host::HostPath;
use sake::text::{Wide, Wtf8};
use sake::win::abi::{self, Guest};
use sake::run::CodePage;
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::kernel32::file::{Started, Unstarted};
use sake::win::kernel32::folders::{Chars, Named, read_name, read_name_units};
use sake::win::kernel32::fullpath;
use sake::win::kernel32::path::{self, PathError};
use sake::win::kernel32::{heap, lookup};
use sake::win::kernel32::vm::Origin;
use sake::win::error::WinError;
use sake::win::kernel32::codepage::{ansi, western_fit, wide};
use sake::win::user32::screen;
use sake::win::{Env, Pending, Reply, Windows, state};

use super::Winmm;

/// winmm が作るスレッドの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Service {
    /// 開いた waveOut の装置ごとの通知のスレッド。
    Wave,
    /// プロセスに一つのマルチメディアの時計のスレッド。
    Timer,
    /// 動画のスレッド ([`super::mcimovie::serve`])。入口は waveOut の通知のスレッドと同じで、スレッドの表が分ける。
    Movie,
}

impl Service {
    /// この種類のスレッドの入口。
    ///
    /// # 契約
    /// - 拒む: 入口を置けなければ `Unsupported`
    /// - 後: 時計のスレッドは時計の入口、他は音の通知の入口 @test(sake::guests mmtimer::the_default_host_matches_windows)
    /// - 変える: win
    pub(super) fn gate(self, win: &mut Windows) -> Result<u32, End> {
        match self {
            Service::Wave | Service::Movie => Ok(Windows::wave_service_gate()),
            Service::Timer => win.timer_service_gate(),
        }
    }
}

/// winmm のスレッド `thread` を、印 `wake` が立つか期限 `deadline` が来るまで眠らせる。
///
/// # 契約
/// - 拒む: 待ちを登録できなければ `Limit`
/// - 後: 眠ったら、起きてからスレッドの仕事をやり直す答え。既に起きる時なら `None` @test(sake::guests mmtimer::the_default_host_matches_windows)
/// - 変える: env
pub(super) fn sleep(env: &mut Env<'_>, thread: ThreadId, wake: ObjectId, deadline: Deadline) -> Result<Option<Reply>, End> {
    match or_limit(env.kernel.wait(thread, &[wake], WaitMode::Any, deadline, Interruptible::No))? {
        Ok(WaitStart::Blocked) => Ok(Some(Reply::Block(Pending::Service))),
        Ok(WaitStart::Done(_)) => Ok(None),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// `service` の入口から始まるスレッドを引数 `parameter` で作り、そのスレッドを起こす資源 (消費する印) も作る。
///
/// # 契約
/// - 拒む: 入口を置けなければ `Unsupported`、資源かスレッドを作れなければ `Limit`
/// - 後: 作って走れるスレッドと、立っていない起こす印 @test(sake::guests mmtimer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — スレッドを作る途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, Service, u32) -> Result<(ThreadId, ObjectId), End>)]
pub(super) fn spawn_service(ctx: &mut Ctx<'_, '_, Winmm>, service: Service, parameter: u32) -> Result<(ThreadId, ObjectId), End> {
    let (win, env) = ctx.whole();
    let gate = service.gate(win)?;
    win.start_service(env, gate, parameter)
}

/// ウィンドウ `hwnd` があるか。
pub(super) fn window_exists(ctx: &Ctx<'_, '_, Winmm>, hwnd: Hwnd) -> bool {
    ctx.view().shared.user32.window(hwnd.0).is_some()
}

/// ウィンドウ `hwnd` の持ち主のスレッドへ、今の時刻とカーソルの位置でメッセージを積む。無いウィンドウなら何もしない。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, Hwnd, u32, u32, u32) -> Result<(), End>)]
pub(super) fn post_to_window(ctx: &mut Ctx<'_, '_, Winmm>, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Result<(), End> {
    let (win, env) = ctx.whole();
    let Some(owner) = win.shared.user32.window(hwnd.0).map(|window| window.thread) else { return Ok(()) };
    let time = TickCount::at(env.kernel.now());
    let pt = win.shared.user32.desktop.cursor;
    sake::win::user32::msg::post(&mut win.shared.user32, env, owner, Message { hwnd: hwnd.0, message, wparam, lparam, time, pt })
}

/// 動画のファイルの関数 `api` の名前の引数 `name` を読み、kernel32 の今のディレクトリから記憶域の道筋にする。
///
/// # 契約
/// - 拒む: kernel32 の `read_path_in` の拒む名前、ゲストへ誤りを返す名前 (Windows で測っていない) なら `End`
/// - 後: 道筋。読めない名前は呼び出し元のスレッドの access violation の答え @test(sake::guests mcistop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中の kome の失敗
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32) -> Result<Result<HostPath, Reply>, End>)]
pub(super) fn movie_path(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, name: u32) -> Result<Result<HostPath, Reply>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    match sake::win::kernel32::folders::read_path_in(&mut Ctx::new(win, env, at), api, name, Chars::Ansi)? {
        Named::Path(path) => Ok(Ok(path)),
        Named::Raise(reply) => Ok(Err(reply)),
        Named::Fail(_) => Err(unsupported(api, WinmmCase::UnopenableMovie)),
    }
}

/// MCI の関数 `api` の文字の引数 `text` を読んで文字にする。
///
/// # 契約
/// - 拒む: NULL か MAX_PATH を超える文字列、変換できないバイト、サロゲートの片割れは `End`
/// - 後: 既定の ANSI のコードページか UTF-16 から読んだ文字。読めなければ access violation の答え @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字列を読む途中の kome の失敗
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32, Chars) -> Result<Result<String, Reply>, End>)]
pub(super) fn command_text(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, text: u32, chars: Chars) -> Result<Result<String, Reply>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    let units = match chars {
        Chars::Ansi => match read_name(win.core.process, env, at, api, text)? {
            Ok(bytes) => wide(&bytes, win.core.code_page),
            Err(reply) => return Ok(Err(reply)),
        },
        Chars::Wide => match read_name_units(&mut Ctx::new(win, env, at), api, text)? {
            Ok(units) => Some(units.into_units()),
            Err(reply) => return Ok(Err(reply)),
        },
    };
    let text = units.and_then(|units| Wtf8::from_units(&units).as_str().map(str::to_owned));
    text.map(Ok).ok_or(unsupported(api, WinmmCase::LoneSurrogateCommand))
}

/// WAVE のファイルの名前 `name` の、kernel32 の今のディレクトリからの道筋と完全な名前。
///
/// # 契約
/// - 拒む: kernel32 の扱わない名前は `End`、ゲストへ誤りを返す名前 (Windows で測っていない) は `Unsupported`
/// - 後: 記憶域の道筋と、`C:\\` から始まる名前 @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (kernel32 へ渡すだけ)
pub(super) fn wave_file(ctx: &Ctx<'_, '_, Winmm>, api: &'static str, name: &str) -> Result<(HostPath, String), End> {
    let current = ctx.view().current_dir();
    let units: Vec<u16> = name.encode_utf16().collect();
    let refused = |error: PathError| match error {
        PathError::Guest(_) => unsupported(api, WinmmCase::BrokenWaveFile),
        PathError::Unsupported(case) => unsupported(api, case),
    };
    let full = fullpath::full_units(&units, current).ok_or(unsupported(api, WinmmCase::BrokenWaveFile))?;
    let resolved = path::resolve_wide(&Wide::new(units), current).map_err(refused)?;
    let full = Wtf8::from_units(&full.bytes).as_str().map(str::to_owned).ok_or(unsupported(api, WinmmCase::LoneSurrogateCommand))?;
    Ok((resolved, full))
}

/// 答えの文 `text` を、`chars` の文字の形の、終わりの 0 まで書けるバイトにする。
///
/// # 契約
/// - 拒む: 既定の ANSI のコードページに無い文字は `End`
/// - 後: 文字の並びと終わりの 0 @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文はどの長さでも (写すだけ)
pub(super) fn answer_text(ctx: &Ctx<'_, '_, Winmm>, api: &'static str, text: &str, chars: Chars) -> Result<Vec<u8>, End> {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    match chars {
        Chars::Ansi => {
            let mut bytes = path::encode_units(&units, ctx.core().code_page).map_err(|_| unsupported(api, WinmmCase::UnmeasuredAnsiName))?;
            bytes.push(0);
            Ok(bytes)
        }
        Chars::Wide => {
            units.push(0);
            Ok(units.iter().flat_map(|unit| unit.to_le_bytes()).collect())
        }
    }
}

/// 答えの文 `text` の、`chars` の文字の形で `room` 文字までの頭。
///
/// # 契約
/// - 拒む: [`answer_text`] の拒むもの。一文字が一つの単位でない文を縮めることは `UnmeasuredAnsiName`
/// - 後: 全て収まれば `None`、他は初めの `room` 文字 @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文はどの長さでも (数えて切るだけ)
pub(super) fn shortened<'t>(ctx: &Ctx<'_, '_, Winmm>, api: &'static str, text: &'t str, chars: Chars, room: usize) -> Result<Option<&'t str>, End> {
    let length = match chars {
        Chars::Ansi => answer_text(ctx, api, text, chars)?.len().saturating_sub(1),
        Chars::Wide => text.encode_utf16().count(),
    };
    if length <= room {
        return Ok(None);
    }
    if !text.is_ascii() {
        return Err(unsupported(api, WinmmCase::UnmeasuredAnsiName));
    }
    text.get(..room).map(Some).ok_or(unsupported(api, WinmmCase::UnmeasuredAnsiName))
}

/// 道筋 `path` の動画のファイル全体の読み込みを始める (kernel32 の [`read_whole`](sake::win::kernel32::file::read_whole))。
///
/// # 契約
/// - 拒む: kernel32 の `read_whole` の拒むものなら `End`
/// - 後: kernel32 の `read_whole` の答え @test(sake::guests mcistop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 開いた後で止まる
///
/// 篩型で絞らない: 道筋はどの値でも (記憶域へ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &HostPath) -> Result<Result<Started, Unstarted>, End>)]
pub(super) fn read_movie(ctx: &mut Ctx<'_, '_, Winmm>, path: &HostPath) -> Result<Result<Started, Unstarted>, End> {
    sake::win::kernel32::file::read_whole(ctx, path, sake::win::kernel32::file::Writers::Allowed)
}

/// ウィンドウ `target` のクライアントの幅と高さ (user32 の [`screen::client_size`])。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `None`
/// - 後: クライアントの幅と高さ @test(sake::guests mcivideo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (読むだけ)
pub(super) fn client_size(ctx: &Ctx<'_, '_, Winmm>, target: Hwnd) -> Option<(u32, u32)> {
    screen::client_size(&ctx.view().shared.user32, target)
}

/// `target` の子に、スレッド `owner` の映すウィンドウを作る (user32 の [`screen::open`])。
///
/// # 契約
/// - 拒む: user32 の `open` の拒むもの
/// - 後: 作ったウィンドウ @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作る途中で止まる
pub(super) fn open_screen(ctx: &mut Ctx<'_, '_, Winmm>, owner: ThreadId, target: Hwnd) -> Result<Hwnd, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    screen::open(&mut Ctx::new(win, env, at), owner, target)
}

/// 映すウィンドウに絵を描いて見せる (user32 の [`screen::show`])。
///
/// # 契約
/// - 拒む: user32 の `show` の拒むもの
/// - 後: 絵を見せた @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
pub(super) fn show_picture(ctx: &mut Ctx<'_, '_, Winmm>, target: Hwnd, picture: &Rc<Frame>) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    screen::show(&mut Ctx::new(win, env, at), target, picture)
}

/// 映す先のウィンドウを隠し、MCI の成功を答える (user32 の [`screen::hide_target`])。
///
/// # 契約
/// - 拒む: user32 の `hide_target` の拒むもの
/// - 後: 映す先が隠れていて、最後のエラーは 0 で 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 送る途中で止まる
pub(super) fn hide_stage(ctx: &mut Ctx<'_, '_, Winmm>, target: Hwnd) -> Result<Reply, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    screen::hide_target(&mut Ctx::new(win, env, at), target)
}

/// 映す先のウィンドウを見せ、MCI の成功を答える (user32 の [`screen::show_target`])。
///
/// # 契約
/// - 拒む: user32 の `show_target` の拒むもの
/// - 後: 映す先が見える様式で、最後のエラーは 0 で 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 送る途中で止まる
pub(super) fn show_stage(ctx: &mut Ctx<'_, '_, Winmm>, target: Hwnd) -> Result<Reply, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    screen::show_target(&mut Ctx::new(win, env, at), target)
}

/// 映すウィンドウを壊し、MCI の成功を答える (user32 の [`screen::close`])。
///
/// # 契約
/// - 拒む: user32 の `close` の拒むもの
/// - 後: 映すウィンドウが無く、最後のエラーは 0 で 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 送る途中で止まる
pub(super) fn close_screen(ctx: &mut Ctx<'_, '_, Winmm>, target: Hwnd, shown: Hwnd) -> Result<Reply, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    screen::close(&mut Ctx::new(win, env, at), target, shown)
}

/// 音の流れの区画を置く `len` バイトの領域をゲストのメモリに確保する (kernel32 の仮想メモリ)。
///
/// # 契約
/// - 拒む: 確保できなければ `End` (尽きれば `Limit`)
/// - 後: 確保した領域の先頭で、中身は 0 @test(sake::guests wasapirender::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保する途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (確保するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<Va, End>)]
pub(super) fn allocate_sound(ctx: &mut Ctx<'_, '_, Winmm>, len: u32) -> Result<Va, End> {
    let reserved = PageLen::covering(len).ok_or(state("音の区画の大きさ"))?;
    let (win, env) = ctx.whole();
    win.allocate(env, reserved, Origin::SoundBuffer)?.map_err(End::Limit)
}

/// [`allocate_sound`] で確保した領域を返す。
///
/// # 契約
/// - 前: `base` は [`allocate_sound`] の領域の先頭 @caller
/// - 拒む: 返せなければ `End`
/// - 後: 領域が無い @test(sake::guests wasapiclient::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 返す途中で止まる
pub(super) fn release_sound(ctx: &mut Ctx<'_, '_, Winmm>, base: Va) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.release(env, base)
}

/// `bytes` を写した新しいブロック (ole32 の CoTaskMemAlloc と同じく、プロセスのヒープから取る)。
///
/// # 契約
/// - 拒む: ヒープから取れなければ `api` の `End`
/// - 後: CoTaskMemFree で返せるブロックの先頭 @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリへ書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, &[u8]) -> Result<u32, End>)]
pub(super) fn task_block(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, bytes: &[u8]) -> Result<u32, End> {
    let len = u32::try_from(bytes.len()).map_err(|_| state("ブロックの大きさ"))?;
    let at = ctx.at();
    let (win, env) = ctx.whole();
    let block = heap::alloc_bytes(&mut Ctx::new(win, env, at), len, false)?.ok_or(unsupported(api, WinmmCase::AudioHeapFull))?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), bytes).or_unsupported(api, WinmmCase::UnwritableAudioOut)?;
    Ok(block)
}

/// mmio の手続きと kernel32 の関数の、ゲストから呼べる入口。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Entry {
    /// winmm の中の mmio の手続き (mmioInstallIOProc が答える番地)。
    Procedure(&'static str),
    /// kernel32 の関数。
    Kernel(&'static str),
}

/// 入口 `entry` の番地。
///
/// # 契約
/// - 拒む: 入口が尽きたら `Unsupported`、kernel32 に無い名前なら `End`
/// - 後: 同じ入口なら同じ番地 @test(sake::guests mmioproc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい入口を足した後で範囲を超えると分かる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, Entry) -> Result<u32, End>)]
pub(super) fn entry(ctx: &mut Ctx<'_, '_, Winmm>, entry: Entry) -> Result<u32, End> {
    let (win, _) = ctx.whole();
    match entry {
        Entry::Procedure(name) => win.missing_gate("winmm.dll", name),
        Entry::Kernel(name) => win.api_gate(sake::win::api::Dll::Kernel32, name),
    }
}

/// プロセスのヒープから `size` バイトのブロックを取る。
///
/// # 契約
/// - 拒む: 取れなければ `None` (ヒープは前のまま)
/// - 後: 頼まれた大きさのブロックの先頭 @test(sake::guests mmiowrite::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (取れなければ `None`)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<Option<u32>, End>)]
pub(super) fn heap_alloc(ctx: &mut Ctx<'_, '_, Winmm>, size: u32) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::alloc_bytes(&mut Ctx::new(win, env, at), size, false)
}

/// プロセスのヒープの使っているブロック `start` を `size` バイトへ伸縮する。
///
/// # 契約
/// - 前: `start` はプロセスのヒープの使っているブロックの先頭 @caller
/// - 拒む: 確保できなければ `None` (前のブロックは残る)
/// - 後: 伸縮したブロックの先頭 (動けば前の中身を写す) @test(sake::guests mmioname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しいブロックを取った後で写す途中で止まる
///
/// 篩型で絞らない: 番地と大きさはどの値でも (取れなければ `None`)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32) -> Result<Option<u32>, End>)]
pub(super) fn heap_resize(ctx: &mut Ctx<'_, '_, Winmm>, start: u32, size: u32) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::resize_bytes(&mut Ctx::new(win, env, at), start, size, false, true)
}

/// プロセスのヒープの使っているブロック `start` を解放する。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
/// - 後: ブロックを解放して `true` @test(sake::guests mmiowrite::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> bool)]
pub(super) fn heap_free(ctx: &mut Ctx<'_, '_, Winmm>, start: u32) -> bool {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::free_bytes(&mut Ctx::new(win, env, at), start)
}

/// 関数 `api` のために、名前 `name` のファイルを kernel32 に探させる。
///
/// # 契約
/// - 拒む: kernel32 の [`lookup::find`] の拒むもの
/// - 後: 完全な名前か、無い訳 @test(sake::guests mmioname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 探す途中で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (kernel32 へ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, &[u8]) -> Result<Result<Vec<u8>, WinError>, End>)]
pub(super) fn find_file(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, name: &[u8]) -> Result<Result<Vec<u8>, WinError>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    lookup::find(&mut Ctx::new(win, env, at), api, name)
}

/// 関数 `api` の UTF-16 の名前の引数 `name` を、既定の ANSI のコードページのバイトにして読む。
///
/// # 契約
/// - 拒む: kernel32 の `read_name_units` の拒むもの。932 の [`ansi`] の拒む文字は `UnmeasuredAnsiName`
/// - 後: 似た文字への置き換えもするバイト (無い文字は `?`)。読めない名前は access violation の答え @test(sake::guests mmiowide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32) -> Result<Result<Vec<u8>, Reply>, End>)]
pub(super) fn read_wide_name(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, name: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    let units = match read_name_units(&mut Ctx::new(win, env, at), api, name)? {
        Ok(units) => units,
        Err(reply) => return Ok(Err(reply)),
    };
    let code_page = ctx.core().code_page;
    let bytes = match code_page {
        CodePage::Western => Some(units.units().iter().map(|unit| western_fit(*unit)).collect()),
        CodePage::Japanese => ansi(units.units(), code_page),
    };
    bytes.map(Ok).ok_or(unsupported(api, WinmmCase::UnmeasuredAnsiName))
}

/// 既定の ANSI のコードページのバイト `bytes` を UTF-16 の終わりの 0 まで書けるバイトにする。
///
/// # 契約
/// - 拒む: 932 で変換できない列なら `None`
/// - 後: 小さい端の単位と終わりの 0 @test(sake::guests mmiowide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
pub(super) fn wide_text(ctx: &Ctx<'_, '_, Winmm>, bytes: &[u8]) -> Option<Vec<u8>> {
    let units = wide(bytes, ctx.view().core.code_page)?;
    Some(units.iter().chain([&0]).flat_map(|unit| unit.to_le_bytes()).collect())
}
