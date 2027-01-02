//! DLL が自分でファイルを作って書き出す入口 (gdi32 のファイルへ書くメタファイル、guest/gdimetafile.golden)。
//!
//! 作るところは CreateFileA・W の CREATE_ALWAYS と同じで、ハンドルはゲストに渡さない。書き終えたファイルは、読むだけ・読む共有だけで開いたまま
//! 持つ (持っている間は、他は読めるが、書くことも消すこともできない)。

use sake::win::portable::SecurityIn;
use sake::end::End;
use sake::guest::Va;
use sake::host::{Create, OpenHow};
use sake::svc::files::{Access, FileKey, Length, Opening, Share};
use sake::win::api::unsupported;
use sake::win::args::{AccessMask, Flags, Number};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::{Ctx, DllState};
use sake::win::error::INVALID_HANDLE_VALUE;
use sake::win::handles::{Handle, Object};
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::file::{issue, writing};
use sake_winapi::encoding::Encoding;
use crate::folders::{Named, read_path_in};
use sake::win::kernel32::look::obstacle_at;
use crate::open::create_file;
use sake::win::kernel32::stat::file_time;
use sake::win::{Outgoing, Reply, state};
use kome::IoId;

/// GENERIC_WRITE。
const GENERIC_WRITE: u32 = 0x4000_0000;
/// FILE_SHARE_READ と FILE_SHARE_WRITE。
const SHARE_READ_WRITE: u32 = 3;
/// CREATE_ALWAYS。
const CREATE_ALWAYS: u32 = 2;
/// FILE_ATTRIBUTE_NORMAL。
const NORMAL: u32 = 0x80;

/// 出力のファイルを作った結果。
#[derive(Debug)]
pub enum Created {
    /// 共有なしで開いたファイル。最後のエラーは、前からあれば ERROR_ALREADY_EXISTS、無ければ 0。
    File(FileKey),
    /// 作れなかった。最後のエラーは書いてある。
    Failed,
    /// 名前を読めない。この応答をそのまま返す。
    Raised(Reply),
    /// 名前がディスクのファイルでない (装置かパイプ)。
    NotAFile,
}

/// 道筋 `name` のファイルを作り直して、書くために共有なしで開く。
///
/// # 契約
/// - 拒む: CreateFileA・W の拒むものは `End`
/// - 後: [`Created`] の通り @test(sake::guests gdimetafile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — CreateFileA・W と同じ
pub fn create_output<D: DllState>(ctx: &mut Ctx<'_, '_, D>, api: &'static str, chars: Encoding, name: Va) -> Result<Created, End> {
    created(ctx, api, (chars, name), Flags(0))
}

/// [`create_output`] と同じで、ほかの読み手と書き手を許して開く (WIC の書くファイルの流れ)。
///
/// # 契約
/// - 拒む: CreateFileA・W の拒むものは `End`
/// - 後: [`Created`] の通り @test(sake::guests wicfilew::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — CreateFileA・W と同じ
pub fn create_shared_output<D: DllState>(ctx: &mut Ctx<'_, '_, D>, api: &'static str, chars: Encoding, name: Va) -> Result<Created, End> {
    created(ctx, api, (chars, name), Flags(SHARE_READ_WRITE))
}

/// 共有の旗 `share` で作り直して開く。
fn created<D: DllState>(ctx: &mut Ctx<'_, '_, D>, api: &'static str, (chars, name): (Encoding, Va), share: Flags) -> Result<Created, End> {
    let mut ctx = ctx.base::<Kernel32>();
    let asked = (name, AccessMask(GENERIC_WRITE), share, SecurityIn::narrow(Va::new(0)), Number(CREATE_ALWAYS), Flags(NORMAL), Handle(0));
    let handle = match create_file(&mut ctx, api, chars, asked)? {
        Reply::Return(INVALID_HANDLE_VALUE) => return Ok(Created::Failed),
        Reply::Return(handle) => Handle(handle),
        reply @ (Reply::Block(_) | Reply::Raise(_) | Reply::Call(_) | Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Ended | Reply::Seh(_) | Reply::Fiber(_)) => return Ok(Created::Raised(reply)),
    };
    let Some(Object::File(key)) = ctx.core().handles.get(handle) else { return Ok(Created::NotAFile) };
    ctx.parts().1.handles.remove(handle);
    Ok(Created::File(key))
}

/// 道筋 `name` のファイルを、他が読む共有で開いたまま持っているため、共有なしでは開けないが、読む共有なら開けるか。
///
/// # 契約
/// - 拒む: [`read_path_in`] の拒むものは `End`
/// - 後: 上の通りなら真。名前を読めなければ偽 @test(sake::guests gdimetafile::the_default_host_matches_windows)
pub fn held_by_reader<D: DllState>(ctx: &mut Ctx<'_, '_, D>, api: &'static str, chars: Encoding, name: Va) -> Result<bool, End> {
    let mut ctx = ctx.base::<Kernel32>();
    let Named::Path(path) = read_path_in(&mut ctx, api, name.get(), chars)? else { return Ok(false) };
    let folded = path.folded();
    let alone = Opening { access: Access::WRITE, share: Share { read: false, write: false, delete: false }, vanishes: false };
    let beside = Opening { share: Share { read: true, ..alone.share }, ..alone };
    Ok(obstacle_at(&mut ctx, &folded, alone).is_some() && obstacle_at(&mut ctx, &folded, beside).is_none())
}

/// 作ったファイル `file` の先頭へ `data` を書く要求を出し、呼び出し元のスレッドをその終端の待ちにする。
///
/// # 契約
/// - 拒む: 表に無いファイルは `End`、他は [`issue`] の拒むもの
/// - 後: 要求を出して番号を返す。要求か待機を作れなければ `None` @test(sake::guests gdimetafile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`issue`] と同じ
pub fn write_output<D: DllState>(ctx: &mut Ctx<'_, '_, D>, file: FileKey, data: Vec<u8>) -> Result<Option<IoId>, End> {
    write_output_at(ctx, file, 0, data)
}

/// 作ったファイル `file` の位置 `at` から `data` を書く要求を出し、呼び出し元のスレッドをその終端の待ちにする。
///
/// # 契約
/// - 拒む: [`write_output`] と同じ
/// - 後: 要求を出して番号を返す。要求か待機を作れなければ `None` @test(sake::guests wicfilew::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`issue`] と同じ
pub fn write_output_at<D: DllState>(ctx: &mut Ctx<'_, '_, D>, file: FileKey, at: u64, data: Vec<u8>) -> Result<Option<IoId>, End> {
    let mut ctx = ctx.base::<Kernel32>();
    let token = ctx.core().files.get(file).ok_or(state("書き出すファイルが表に無い"))?.token();
    let transfer = writing(&mut ctx, (file, token), at, sake::host::Payload::new(data))?;
    issue(&mut ctx, Outgoing::Storage(transfer), Some(file))
}

/// 書き終えたファイル `file` を閉じ、読むだけ・読む共有だけで開き直す。
///
/// # 契約
/// - 拒む: 表に無いファイルは `End`、開き直せなければ `api` の `Unsupported`
/// - 後: 長さ `len` と書いた時刻を伝え、開き直したファイルを返す @test(sake::guests gdimetafile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 閉じた後で開き直せなければ止まる
/// - 順序: 閉じてから開き直す
pub fn finish_output<D: DllState>(ctx: &mut Ctx<'_, '_, D>, api: &'static str, file: FileKey, len: u64) -> Result<FileKey, End> {
    let mut ctx = ctx.base::<Kernel32>();
    let folded = ctx.core().files.path(file).cloned().ok_or(state("書き終えたファイルが表に無い"))?;
    close_output(&mut ctx, file, len);
    let (_, core, env) = ctx.parts();
    let how = OpenHow { read: true, write: false, create: Create::Never, truncate: false };
    let opened = env.host.open(&folded.clone().into_path(), how).map_err(|_| unsupported(api, Kernel32Case::OutputNotReopened))?;
    let share = Share { read: true, write: false, delete: false };
    Ok(core.files.insert(opened.file, folded, Opening { access: Access::READ, share, vanishes: false }, len))
}

/// 長さ `len` バイトを書き終えたファイル `file` を閉じる。
///
/// # 契約
/// - 後: 長さと書いた時刻を伝えて、表から外してホストで閉じる。表に無ければ何もしない @test(sake::guests gdipsave::the_default_host_matches_windows)
pub fn close_output<D: DllState>(ctx: &mut Ctx<'_, '_, D>, file: FileKey, len: u64) {
    let mut ctx = ctx.base::<Kernel32>();
    let now = file_time(&mut ctx);
    let (_, core, env) = ctx.parts();
    core.files.finish_writing(file, Length { len, now }, env.host);
}

/// 開いたままのファイル `file` へ `wrote` を書き終えた。
///
/// # 契約
/// - 後: 長さと書いた時刻を伝え、ファイルは開いたまま @test(sake::guests wicfilew::the_default_host_matches_windows)
pub fn wrote_output<D: DllState>(ctx: &mut Ctx<'_, '_, D>, file: FileKey, wrote: sake_geom::Span<u64>) {
    let mut ctx = ctx.base::<Kernel32>();
    let now = file_time(&mut ctx);
    let (_, core, env) = ctx.parts();
    core.files.end_at(file, wrote, Some(now), false, env.host);
}

/// DLL が持っている出力のファイル `file` を閉じる。
///
/// # 契約
/// - 後: ファイルを表から外してホストで閉じる @test(sake::guests gdimetafile::the_default_host_matches_windows)
pub fn release_output<D: DllState>(ctx: &mut Ctx<'_, '_, D>, file: FileKey) {
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, 0, env.host);
}
