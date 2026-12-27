//! 名前付きのパイプの端への頼みと問い合わせ (kernel32 の ConnectNamedPipe・DisconnectNamedPipe・TransactNamedPipe・
//! SetNamedPipeHandleState・GetNamedPipeHandleStateA・GetNamedPipeInfo)。
//!
//! 段階ごとの答えは [`super::link`] が決める
//! (Windows 実機 guest/npstate.golden・guest/npmessage.golden)。

use sake::win::args::{DataLength, Flags};
use sake_cpu::exec::Access;
use sake_kernel32_core::pipe::info::mode_of;
use sake_kernel32_core::pipe::link::Work;
use sake::win::kernel32::pipe::{Asked, Outs, Rights, Side};
use crate::pipe::{end_of, start};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::{Reply, abi};
use sake::win::abi::Guest;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::{Side as Touch, WinError};
use sake::win::handles::{Handle, Object};
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::notice::Notice;

/// 関数の表。
pub static APIS: [Api; 9] = [
    api!(Kernel32, "GetNamedPipeClientProcessId", get_named_pipe_client_process_id),
    api!(Kernel32, "GetNamedPipeServerProcessId", get_named_pipe_server_process_id),
    api!(Kernel32, "ConnectNamedPipe", connect_named_pipe),
    api!(Kernel32, "DisconnectNamedPipe", disconnect_named_pipe),
    api!(Kernel32, "GetNamedPipeHandleStateA", get_named_pipe_handle_state_a),
    api!(Kernel32, "GetNamedPipeHandleStateW", get_named_pipe_handle_state_w),
    api!(Kernel32, "GetNamedPipeInfo", get_named_pipe_info),
    api!(Kernel32, "SetNamedPipeHandleState", set_named_pipe_handle_state),
    api!(Kernel32, "TransactNamedPipe", transact_named_pipe),
];

/// `ConnectNamedPipe(端, OVERLAPPED)`。
///
/// # 契約
/// - 拒む: [`end_of`]・[`start`] の拒むもの
/// - 後: 相手がつながるまで待って TRUE。ファイルと NUL は ERROR_INVALID_FUNCTION、他のハンドルは ERROR_INVALID_HANDLE、段階の合わない端は [`super::link`] のエラーで FALSE @test(sake::guests npstate::the_default_host_matches_windows) @test(sake::guests npmessage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`start`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn connect_named_pipe(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, overlapped): (Handle, Va)) -> Result<Reply, End> {
    const API: &str = "ConnectNamedPipe";
    let end = match end_of(ctx, API, handle.0, WinError::INVALID_FUNCTION)? {
        Ok(end) => end,
        Err(error) => return ctx.fail(error, FALSE),
    };
    match overlapping(ctx, overlapped)? {
        Ok(notice) => start(ctx, end, Work::Connect, Outs::Nothing, notice),
        Err(reply) => Ok(reply),
    }
}

/// つなぎと往復の OVERLAPPED (0 は無し) を読んで要求を始める。
///
/// # 契約
/// - 拒む: [`notice::begun`]・[`notice::placed`] の拒むもの
/// - 後: 結果を書く所。触れられない OVERLAPPED とイベントでないハンドルはその返事 @test(sake::guests npasync::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`notice::placed`] に従う
fn overlapping(ctx: &mut Ctx<'_, '_, Kernel32>, overlapped: Va) -> Result<Result<Option<Notice>, Reply>, End> {
    if overlapped.get() == 0 {
        return Ok(Ok(None));
    }
    let area = match crate::notice::begun(ctx, overlapped.get())? {
        Ok(area) => area,
        Err(reply) => return Ok(Err(reply)),
    };
    match crate::notice::placed(ctx, Some(area), false)? {
        Ok(notice) => Ok(Ok(notice)),
        Err(error) => ctx.fail(error, FALSE).map(Err),
    }
}

/// `DisconnectNamedPipe(端)`。
///
/// # 契約
/// - 拒む: [`end_of`]・[`start`] の拒むもの
/// - 後: 読まれていないものを捨てて相手を切って TRUE。ファイルと NUL は ERROR_INVALID_FUNCTION、他のハンドルは ERROR_INVALID_HANDLE、段階の合わない端は [`super::link`] のエラーで FALSE @test(sake::guests npstate::the_default_host_matches_windows) @test(sake::guests npmessage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`start`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn disconnect_named_pipe(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    match end_of(ctx, "DisconnectNamedPipe", handle.0, WinError::INVALID_FUNCTION)? {
        Ok(end) => start(ctx, end, Work::Disconnect, Outs::Nothing, None),
        Err(error) => ctx.fail(error, FALSE),
    }
}

/// `GetNamedPipeInfo(端, 作り, 書く側の大きさ, 読む側の大きさ, 作れる数)`。
///
/// # 契約
/// - 拒む: [`end_of`]・[`start`] の拒むもの
/// - 後: NULL でない所へ値を書いて TRUE。ファイルと NUL は ERROR_INVALID_PARAMETER、他のハンドルは ERROR_INVALID_HANDLE、書くだけのサーバーの端は ERROR_ACCESS_DENIED、サーバーが切った端は ERROR_PIPE_NOT_CONNECTED で FALSE @test(sake::guests npname::the_default_host_matches_windows) @test(sake::guests npstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`start`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Flags, Va, Va, Va)) -> Result<Reply, End>)]
fn get_named_pipe_info(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, flags, out, input, most): (Handle, Flags, Va, Va, Va)) -> Result<Reply, End> {
    look(ctx, "GetNamedPipeInfo", handle.0, Asked::Info([flags.0, out.get(), input.get(), most.get()]))
}

/// GetNamedPipeHandleState の引数。
type StateArgs = (Handle, Va, Va, Va, Va, Va, DataLength);

/// `GetNamedPipeHandleStateA(端, 読み方と待ち方, 開いている数, 集める数, 集める時間, 利用者の名前, その大きさ)`。
///
/// # 契約
/// - 拒む: [`handle_state`] の拒むもの
/// - 後: [`handle_state`] と同じ @test(sake::guests npmessage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`handle_state`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, Va, Va, Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_named_pipe_handle_state_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Handle, Va, Va, Va, Va, Va, DataLength)) -> Result<Reply, End> {
    handle_state(ctx, "GetNamedPipeHandleStateA", args)
}

/// `GetNamedPipeHandleStateW(端, 読み方と待ち方, 開いている数, 集める数, 集める時間, 利用者の名前, その大きさ)`。
///
/// # 契約
/// - 拒む: [`handle_state`] の拒むもの
/// - 後: [`handle_state`] と同じ @test(sake::guests npopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`handle_state`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, Va, Va, Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_named_pipe_handle_state_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Handle, Va, Va, Va, Va, Va, DataLength)) -> Result<Reply, End> {
    handle_state(ctx, "GetNamedPipeHandleStateW", args)
}

/// A 版か W 版の GetNamedPipeHandleState (利用者の名前の文字だけが違う)。
///
/// # 契約
/// - 拒む: 利用者の名前を求めるものは `Unsupported`。[`end_of`]・[`start`] の拒むもの
/// - 後: NULL でない所へ値を書いて TRUE。同じ計算機の端に集める数か時間を求めれば ERROR_INVALID_PARAMETER、他は [`get_named_pipe_info`] と同じ断り @test(sake::guests npname::the_default_host_matches_windows) @test(sake::guests npmessage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`start`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn handle_state(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, (handle, mode, instances, collect, timeout, user, _size): StateArgs) -> Result<Reply, End> {
    if user.get() != 0 {
        return Err(unsupported(api, Kernel32Case::PipeUserName));
    }
    if collect.get() != 0 || timeout.get() != 0 {
        return collected(ctx, api, handle.0, Rights::READ_ATTRIBUTES);
    }
    look(ctx, api, handle.0, Asked::State([mode.get(), instances.get()]))
}

/// 同じ計算機の端に、集める数か時間を求めた答え。
///
/// # 契約
/// - 拒む: 権利の無い端とつながりの無い端は `Unsupported` (断る順を測っていない)。[`end_of`] の拒むもの
/// - 後: 端なら ERROR_INVALID_PARAMETER、他は [`end_of`] のエラーで FALSE @test(sake::guests npmessage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Rights) -> Result<Reply, End>)]
fn collected(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32, rights: Rights) -> Result<Reply, End> {
    let error = match end_of(ctx, api, handle, WinError::INVALID_PARAMETER)? {
        Ok(end) if ctx.dll().pipes.rights(end)?.has(rights) && ctx.dll().pipes.joined(end).is_some() => WinError::INVALID_PARAMETER,
        Ok(_) => return Err(unsupported(api, Kernel32Case::CollectOnLimitedPipe)),
        Err(error) => error,
    };
    ctx.fail(error, FALSE)
}

/// 端のハンドル `handle` に問い合わせる。
///
/// # 契約
/// - 拒む: [`end_of`]・[`start`] の拒むもの
/// - 後: `at` に答えを書いて TRUE。READ_ATTRIBUTES の無い端は ERROR_ACCESS_DENIED で FALSE @test(sake::guests npstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`start`] に従う
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Asked) -> Result<Reply, End>)]
fn look(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32, at: Asked) -> Result<Reply, End> {
    let end = match end_of(ctx, api, handle, WinError::INVALID_PARAMETER)? {
        Ok(end) => end,
        Err(error) => return ctx.fail(error, FALSE),
    };
    if !ctx.dll().pipes.rights(end)?.has(Rights::READ_ATTRIBUTES) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    start(ctx, end, Work::Look, Outs::Asked { end, at }, None)
}

/// `SetNamedPipeHandleState(端, 読み方と待ち方, 集める数, 集める時間)`。
///
/// # 契約
/// - 拒む: [`collected`]・[`end_of`]・[`start`] の拒むもの
/// - 後: 読み方と待ち方を変えて TRUE (NULL ならハンドルも見ずに TRUE)。NUL は ERROR_INVALID_FUNCTION、ファイルは ERROR_INVALID_PARAMETER、他のハンドルは ERROR_INVALID_HANDLE。知らないビットとバイトのパイプのメッセージの読み方は ERROR_INVALID_PARAMETER、WRITE_ATTRIBUTES の無い端は ERROR_ACCESS_DENIED、読み書きの済んでいない端を待たなくすれば ERROR_PIPE_BUSY で FALSE @test(sake::guests npmessage::the_default_host_matches_windows) @test(sake::guests npstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`start`] に従う
/// - 順序: 知らないビット → ハンドル → 権利 → つながり → 読み方
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, Va, Va)) -> Result<Reply, End>)]
fn set_named_pipe_handle_state(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, mode, collect, timeout): (Handle, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "SetNamedPipeHandleState";
    if collect.get() != 0 || timeout.get() != 0 {
        if mode.get() != 0 {
            return Err(unsupported(API, Kernel32Case::CollectOnLimitedPipe));
        }
        return collected(ctx, API, handle.0, Rights::WRITE_ATTRIBUTES);
    }
    if mode.get() == 0 {
        return Ok(Reply::Return(TRUE));
    }
    let mode = match ctx.read_or_raise::<u32>(mode)? {
        Ok(value) => mode_of(value),
        Err(reply) => return Ok(reply),
    };
    let Some(mode) = mode else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    let other = if matches!(ctx.core().handles.get(handle), Some(Object::Null)) { WinError::INVALID_FUNCTION } else { WinError::INVALID_PARAMETER };
    let end = match end_of(ctx, API, handle.0, other)? {
        Ok(end) => end,
        Err(error) => return ctx.fail(error, FALSE),
    };
    if !ctx.dll().pipes.rights(end)?.has(Rights::WRITE_ATTRIBUTES) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    if mode.message && ctx.dll().pipes.joined(end).is_some_and(|(_, _, pipe)| !pipe.family.message) {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    start(ctx, end, Work::Reshape(mode), Outs::Nothing, None)
}

/// `TransactNamedPipe(端, 送るもの, その長さ, 受け取る所, その長さ, 転送量, OVERLAPPED)`。
///
/// # 契約
/// - 拒む: [`end_of`]・[`start`] の拒むもの
/// - 後: 書いてから返事を一つ読んで TRUE。返事に読み残しがあれば ERROR_MORE_DATA、ファイルと NUL は ERROR_INVALID_FUNCTION、他のハンドルは ERROR_INVALID_HANDLE、読み書きの両方の権利の無い端は ERROR_ACCESS_DENIED、触れないバッファはその誤り、段階か読み方の合わない端は [`super::link`] のエラーで FALSE @test(sake::guests npmessage::the_default_host_matches_windows) @test(sake::guests npstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`start`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Va, DataLength, Va, Va)) -> Result<Reply, End>)]
fn transact_named_pipe(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, send, send_len, buffer, len, count, overlapped): (Handle, Va, DataLength, Va, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "TransactNamedPipe";
    let end = match end_of(ctx, API, handle.0, WinError::INVALID_FUNCTION)? {
        Ok(end) => end,
        Err(error) => return ctx.fail(error, FALSE),
    };
    if !ctx.dll().pipes.rights(end)?.has(Rights::READ.with(Rights::WRITE)) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    let touched = match abi::probe(ctx.process(), ctx.env(), buffer, host_len(len.0), Access::Write).or_fault()? {
        Ok(()) => abi::read_vec(ctx.process(), ctx.env(), send, host_len(send_len.0)).or_fault()?.map_err(|fault| WinError::of_buffer(fault, Touch::In)),
        Err(fault) => Err(WinError::of_buffer(fault, Touch::Out)),
    };
    match touched {
        Ok(bytes) => match overlapping(ctx, overlapped)? {
            Ok(notice) => start(ctx, end, Work::Trade(bytes, host_len(len.0)), Outs::Read { buffer, count }, notice),
            Err(reply) => Ok(reply),
        },
        Err(error) => ctx.fail(error, FALSE),
    }
}

/// `GetNamedPipeServerProcessId(端, 番号)`。
///
/// # 契約
/// - 拒む: [`opener_id`] の拒むもの
/// - 後: サーバーの端を作ったプロセスの番号 ([`opener_id`]) @test(sake::guests procmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`opener_id`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn get_named_pipe_server_process_id(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, out): (Handle, Va)) -> Result<Reply, End> {
    opener_id(ctx, "GetNamedPipeServerProcessId", handle.0, out, Side::Server)
}

/// `GetNamedPipeClientProcessId(端, 番号)`。
///
/// # 契約
/// - 拒む: [`opener_id`] の拒むもの
/// - 後: クライアントの端をつないだプロセスの番号 ([`opener_id`]) @test(sake::guests procmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`opener_id`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn get_named_pipe_client_process_id(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, out): (Handle, Va)) -> Result<Reply, End> {
    opener_id(ctx, "GetNamedPipeClientProcessId", handle.0, out, Side::Client)
}

/// 端 `handle` のつながりの `side` の側を開いたプロセスの番号を `out` へ書く。
///
/// # 契約
/// - 拒む: コンソール・ソケット・レジストリのキーのハンドル、番号を覚えていないつながり、サーバーの番号でない問い合わせの NULL の出力先とパイプの端でないハンドルの NULL の出力先は `Unsupported`
/// - 後: 番号を書いて TRUE (最後のエラーは変えない)。ファイルと NUL は ERROR_INVALID_FUNCTION、他のハンドルは ERROR_INVALID_HANDLE、サーバーが切ったクライアントの端は ERROR_PIPE_NOT_CONNECTED、クライアントの居ないつながりのクライアントの番号は ERROR_NOT_FOUND、サーバーの番号の NULL の出力先は ERROR_INSUFFICIENT_BUFFER で FALSE @test(sake::guests procmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番号か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Va, Side) -> Result<Reply, End>)]
fn opener_id(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32, out: Va, side: Side) -> Result<Reply, End> {
    let found = end_of(ctx, api, handle, WinError::INVALID_FUNCTION)?;
    if out.get() == 0 {
        return match (found, side) {
            (Ok(_), Side::Server) => ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE),
            (Ok(_), Side::Client) | (Err(_), _) => Err(unsupported(api, Kernel32Case::NullProcessIdOut)),
        };
    }
    let end = match found {
        Ok(end) => end,
        Err(error) => return ctx.fail(error, FALSE),
    };
    match ctx.dll().pipes.opener(end, side) {
        Some(Ok(id)) => {
            if let Err(reply) = ctx.write_or_raise(out, &id.to_le_bytes())? {
                return Ok(reply);
            }
            Ok(Reply::Return(TRUE))
        }
        Some(Err(error)) => ctx.fail(error, FALSE),
        None => Err(unsupported(api, Kernel32Case::UnknownPipeOpener)),
    }
}
