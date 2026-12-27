//! コンソールの画面と入力の関数 (kernel32 の GetConsoleMode・WriteConsoleW など)。
//!
//! sake のプロセスの標準の入出力は、ホストの受け渡すパイプか NUL で、コンソールの画面と入力の入れ物は持たない。コンソールでない
//! ハンドルへの答えは、読み書きの関数だけがハンドルの種類で変わり、他は種類によらず ERROR_INVALID_HANDLE になる。どの関数も受け取り先に
//! 触れない (Windows 実機 guest/conhandle.golden)。

use sake::guest::Va;
use sake::win::args::{DataLength, Flags, Number};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, api, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::{Handle, Object};
use sake::win::kernel32::Kernel32;

/// 関数の表。
pub static APIS: [Api; 11] = [
    api!(Kernel32, "GetConsoleMode", portable get_console_mode),
    api!(Kernel32, "SetConsoleMode", portable set_console_mode),
    api!(Kernel32, "GetConsoleScreenBufferInfo", portable get_console_screen_buffer_info),
    api!(Kernel32, "SetConsoleTextAttribute", set_console_text_attribute),
    api!(Kernel32, "SetConsoleCursorPosition", set_console_cursor_position),
    api!(Kernel32, "GetNumberOfConsoleInputEvents", get_number_of_console_input_events),
    api!(Kernel32, "FlushConsoleInputBuffer", flush_console_input_buffer),
    api!(Kernel32, "WriteConsoleA", write_console_a),
    api!(Kernel32, "WriteConsoleW", portable write_console_w),
    api!(Kernel32, "ReadConsoleA", read_console_a),
    api!(Kernel32, "ReadConsoleW", portable read_console_w),
];

/// コンソールへの求め方。答えはハンドルの種類との組で決まる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    /// 画面か入力の入れ物の状態を聞くか変える。
    Screen,
    /// 画面へ書く。
    Write,
    /// 入力から読む。
    Read,
}

/// コンソールでないハンドルの指すもの `object` へ `asked` を求めたときの最後のエラー。
///
/// # 契約
/// - 拒む: レジストリのキー・デスクトップ・ウィンドウ ステーション・ソケットのハンドルは Windows で測っていない
/// - 後: 装置 (パイプの端・NUL・標準出力と標準エラー) の読み書きは ERROR_INVALID_FUNCTION、ファイルから読むのは ERROR_INVALID_PARAMETER、他は無いハンドルも含めて ERROR_INVALID_HANDLE @kani(console_refusals) @test(sake::guests conhandle::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (種類を見るだけ)
const fn refusal(object: Option<Object>, asked: Asked) -> Result<WinError, Kernel32Case> {
    match (object, asked) {
        (Some(Object::Key(..) | Object::Desktop | Object::Station), _) => Err(Kernel32Case::RegistryKeyHandle),
        (Some(Object::Socket(_)), _) => Err(Kernel32Case::SocketHandle),
        (Some(Object::Directory(_)), _) => Err(Kernel32Case::DirectoryHandle),
        (Some(Object::Null | Object::Pipe(_) | Object::ConsoleOutput(_)), Asked::Write | Asked::Read) => Ok(WinError::INVALID_FUNCTION),
        (Some(Object::File(_)), Asked::Read) => Ok(WinError::INVALID_PARAMETER),
        (Some(Object::Null | Object::Pipe(_) | Object::ConsoleOutput(_)), Asked::Screen)
        | (Some(Object::File(_)), Asked::Screen | Asked::Write)
        | (Some(Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_)) | None, _) => Ok(WinError::INVALID_HANDLE),
    }
}

/// ハンドル `handle` へ `asked` を求めた関数 `api` の返事。
///
/// # 契約
/// - 拒む: [`refusal`] の拒むハンドル、または最後のエラーを書けなければ `End`
/// - 後: 最後のエラーを [`refusal`] の値にして FALSE @test(sake::guests conhandle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Handle, Asked) -> Result<Reply, End>)]
fn refuse(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle, asked: Asked) -> Result<Reply, End> {
    match refusal(ctx.core().handles.get(handle), asked) {
        Ok(error) => ctx.fail(error, FALSE),
        Err(case) => Err(unsupported(api, case)),
    }
}

/// # 契約
/// - 拒む: [`refuse`] の拒むもの
/// - 後: 何も書かず、[`refuse`] の `Screen` の返事 @test(sake::guests conhandle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`refuse`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn get_console_mode(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, _): (Handle, Va)) -> Result<Reply, End> {
    refuse(ctx, "GetConsoleMode", handle, Asked::Screen)
}

/// # 契約
/// - 拒む: [`refuse`] の拒むもの
/// - 後: 何も書かず、[`refuse`] の `Screen` の返事 @test(sake::guests conhandle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`refuse`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Flags)) -> Result<Reply, End>)]
fn set_console_mode(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, _): (Handle, Flags)) -> Result<Reply, End> {
    refuse(ctx, "SetConsoleMode", handle, Asked::Screen)
}

/// # 契約
/// - 拒む: [`refuse`] の拒むもの
/// - 後: 何も書かず、[`refuse`] の `Screen` の返事 @test(sake::guests conhandle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`refuse`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn get_console_screen_buffer_info(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, _): (Handle, Va)) -> Result<Reply, End> {
    refuse(ctx, "GetConsoleScreenBufferInfo", handle, Asked::Screen)
}

/// # 契約
/// - 拒む: [`refuse`] の拒むもの
/// - 後: 何も書かず、[`refuse`] の `Screen` の返事 @test(sake::guests conhandle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`refuse`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Flags)) -> Result<Reply, End>)]
fn set_console_text_attribute(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, _): (Handle, Flags)) -> Result<Reply, End> {
    refuse(ctx, "SetConsoleTextAttribute", handle, Asked::Screen)
}

/// # 契約
/// - 拒む: [`refuse`] の拒むもの
/// - 後: 何も書かず、[`refuse`] の `Screen` の返事 @test(sake::guests conhandle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`refuse`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Number)) -> Result<Reply, End>)]
fn set_console_cursor_position(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, _): (Handle, Number)) -> Result<Reply, End> {
    refuse(ctx, "SetConsoleCursorPosition", handle, Asked::Screen)
}

/// # 契約
/// - 拒む: [`refuse`] の拒むもの
/// - 後: 何も書かず、[`refuse`] の `Screen` の返事 @test(sake::guests conhandle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`refuse`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn get_number_of_console_input_events(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, _): (Handle, Va)) -> Result<Reply, End> {
    refuse(ctx, "GetNumberOfConsoleInputEvents", handle, Asked::Screen)
}

/// # 契約
/// - 拒む: [`refuse`] の拒むもの
/// - 後: 何も書かず、[`refuse`] の `Screen` の返事 @test(sake::guests conhandle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`refuse`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn flush_console_input_buffer(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    refuse(ctx, "FlushConsoleInputBuffer", handle, Asked::Screen)
}

/// # 契約
/// - 拒む: [`refuse`] の拒むもの
/// - 後: 何も書かず、[`refuse`] の `Write` の返事 @test(sake::guests conhandle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`refuse`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Va, Va)) -> Result<Reply, End>)]
fn write_console_a(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, _, _, _, _): (Handle, Va, DataLength, Va, Va)) -> Result<Reply, End> {
    refuse(ctx, "WriteConsoleA", handle, Asked::Write)
}

/// # 契約
/// - 拒む: [`refuse`] の拒むもの
/// - 後: 何も書かず、[`refuse`] の `Write` の返事 @test(sake::guests conhandle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`refuse`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Va, Va)) -> Result<Reply, End>)]
fn write_console_w(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, _, _, _, _): (Handle, Va, DataLength, Va, Va)) -> Result<Reply, End> {
    refuse(ctx, "WriteConsoleW", handle, Asked::Write)
}

/// # 契約
/// - 拒む: [`refuse`] の拒むもの
/// - 後: 何も書かず、[`refuse`] の `Read` の返事 @test(sake::guests conhandle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`refuse`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Va, Va)) -> Result<Reply, End>)]
fn read_console_a(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, _, _, _, _): (Handle, Va, DataLength, Va, Va)) -> Result<Reply, End> {
    refuse(ctx, "ReadConsoleA", handle, Asked::Read)
}

/// # 契約
/// - 拒む: [`refuse`] の拒むもの
/// - 後: 何も書かず、[`refuse`] の `Read` の返事 @test(sake::guests conhandle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`refuse`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Va, Va)) -> Result<Reply, End>)]
fn read_console_w(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, _, _, _, _): (Handle, Va, DataLength, Va, Va)) -> Result<Reply, End> {
    refuse(ctx, "ReadConsoleW", handle, Asked::Read)
}

#[cfg(kani)]
mod proofs;
