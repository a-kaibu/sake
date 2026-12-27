//! 16 ビットの Windows から残るファイルの関数 (kernel32 の `_lopen`・`_lcreat`・`_lclose`・`_lread`・`_hread`・`_lwrite`・
//! `_hwrite`・`_llseek`)。
//!
//! どれも今のファイルの関数の上に乗る: `_lopen` は OPEN_EXISTING、`_lcreat` は CREATE_ALWAYS の CreateFileA、`_llseek` は上の
//! 半分の指し先の無い SetFilePointer。失敗は HFILE_ERROR (-1) を返し、読み書きは転送量そのものを返す。長さ 0 の書き込みは
//! 何も書かずにファイルの長さを今の位置にする (guest/lfile.golden)。

use sake::win::portable::SecurityIn;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, api, unsupported};
use sake::win::args::{AccessMask, DataLength, Flags, Hfile, Number, Offset, SeekOrigin};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::handles::Handle;
use sake::win::kernel32::Kernel32;
use crate::close::close_handle;
use sake::win::kernel32::file::{Asked, transfer};
use crate::file::resize;
use crate::folders::Chars;
use crate::open::{FILE_SHARE_READ, FILE_SHARE_WRITE, create_file};
use sake_kernel32_core::files::open::{CREATE_ALWAYS, GENERIC_READ, GENERIC_WRITE, OPEN_EXISTING};
use crate::seek::move_pointer;
use sake::win::report::{HFILE_ERROR, Report};
use sake_cpu::exec::Access;

/// 関数の表。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "_hread", hread),
    api!(Kernel32, "_hwrite", hwrite),
    api!(Kernel32, "_lclose", lclose),
    api!(Kernel32, "_lcreat", lcreat),
    api!(Kernel32, "_llseek", llseek),
    api!(Kernel32, "_lopen", lopen),
    api!(Kernel32, "_lread", lread),
    api!(Kernel32, "_lwrite", lwrite),
];

/// FILE_ATTRIBUTE_NORMAL。
const NORMAL: u32 = 0x80;
/// `_lcreat` で測った属性 (guest/lfile.golden の lcreat.attributes)。
const CREATE_ATTRIBUTES: u32 = 0x1 | 0x2 | 0x4 | VOLUME_LABEL | 0x10 | 0x20 | 0x80 | 0x100;
/// MS-DOS のボリュームのラベルの属性。Windows は読み捨てる (guest/lfile.golden の lcreat.attributes=8)。
const VOLUME_LABEL: u32 = 0x8;
/// `_lopen` の共有を表すビット。
const SHARE_BITS: u32 = 0x70;
/// SetFilePointer の起点の最も大きい値 (FILE_END)。
const LAST_ORIGIN: u32 = 2;

/// `_lopen` の開き方 `mode` の、CreateFileA の権利と共有。
///
/// # 契約
/// - 後: 権利は、ビット 1 があれば読み書き、無くてビット 0 があれば書くだけ、他は読むだけ。共有は、OF_SHARE_EXCLUSIVE (0x10) なら無し、OF_SHARE_DENY_WRITE (0x20) なら読み、OF_SHARE_DENY_READ (0x30) なら書き、他 (0 と 0x40 以上) は読み書き。どちらも消す共有は許さず、他のビットは見ない @kani(hfile_open_modes) @test(sake::guests lfile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 開き方はどの値でも (ビットを見るだけ)
pub(crate) const fn open_mode(mode: u32) -> (u32, u32) {
    let access = match (mode & 2 != 0, mode & 1 != 0) {
        (true, _) => GENERIC_READ | GENERIC_WRITE,
        (false, true) => GENERIC_WRITE,
        (false, false) => GENERIC_READ,
    };
    let share = match mode & SHARE_BITS {
        0x10 => 0,
        0x20 => FILE_SHARE_READ,
        0x30 => FILE_SHARE_WRITE,
        _ => FILE_SHARE_READ | FILE_SHARE_WRITE,
    };
    (access, share)
}

/// `_lcreat` の属性 `attributes` の、CreateFileA に渡す値。
///
/// # 契約
/// - 拒む: 測っていない属性があれば `None`
/// - 後: MS-DOS のラベルのビットだけを落とした値 @kani(hfile_created_attributes) @test(sake::guests lfile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 属性はどの値でも (ビットを見るだけ)
const fn created_attributes(attributes: u32) -> Option<u32> {
    if attributes & !CREATE_ATTRIBUTES == 0 { Some(attributes & !VOLUME_LABEL) } else { None }
}

/// CloseHandle の答え `closed` の、`_lclose` の答え。
///
/// # 契約
/// - 拒む: なし
/// - 後: FALSE は HFILE_ERROR、他は 0 @kani(hfile_closed) @test(sake::guests lfile::the_default_host_matches_windows)
#[flux_rs::spec(fn(u32) -> u32{v: v == 0 || v == 0xFFFF_FFFF})]
const fn closed(closed: u32) -> u32 {
    if closed == FALSE { HFILE_ERROR } else { 0 }
}

/// 在るファイルを開く。
///
/// # 契約
/// - 拒む: `create_file` の拒むもの
/// - 後: [`open_mode`] の権利と共有の OPEN_EXISTING の `create_file` の答え (開けなければ HFILE_ERROR は INVALID_HANDLE_VALUE と同じ値) @test(sake::guests lfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `create_file` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Flags)) -> Result<Reply, End>)]
fn lopen(ctx: &mut Ctx<'_, '_, Kernel32>, (name, mode): (Va, Flags)) -> Result<Reply, End> {
    let (access, share) = open_mode(mode.0);
    create_file(ctx, "_lopen", Chars::Ansi, (name, AccessMask(access), Flags(share), SecurityIn::narrow(Va::new(0)), Number(OPEN_EXISTING), Flags(NORMAL), Handle(0)))
}

/// ファイルを作るか空にして、読み書きに開く。
///
/// # 契約
/// - 拒む: 測っていない属性、`create_file` の拒むもの
/// - 後: 属性 `attributes` (MS-DOS のラベルのビットは読み捨てる) と読み書きの権利と共有の CREATE_ALWAYS の `create_file` の答え @test(sake::guests lfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `create_file` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Flags)) -> Result<Reply, End>)]
fn lcreat(ctx: &mut Ctx<'_, '_, Kernel32>, (name, attributes): (Va, Flags)) -> Result<Reply, End> {
    const API: &str = "_lcreat";
    let attributes = created_attributes(attributes.0).ok_or(unsupported(API, Kernel32Case::OtherFileAttributes))?;
    create_file(ctx, API, Chars::Ansi, (name, AccessMask(GENERIC_READ | GENERIC_WRITE), Flags(FILE_SHARE_READ | FILE_SHARE_WRITE), SecurityIn::narrow(Va::new(0)), Number(CREATE_ALWAYS), Flags(attributes), Handle(0)))
}

/// 開いたファイルを閉じる。
///
/// # 契約
/// - 拒む: `close_handle` の拒むもの
/// - 後: CloseHandle が閉じれば 0、断れば HFILE_ERROR (最後のエラーは CloseHandle のもの) @test(sake::guests lfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `close_handle` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hfile,)) -> Result<Reply, End>)]
fn lclose(ctx: &mut Ctx<'_, '_, Kernel32>, (file,): (Hfile,)) -> Result<Reply, End> {
    Ok(match close_handle(ctx, (Handle(file.0),))? {
        Reply::Return(value) => Reply::Return(closed(value)),
        reply @ (Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Fiber(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_)) => reply,
    })
}

/// 位置を動かす。
///
/// # 契約
/// - 拒む: `move_pointer` の拒むもの
/// - 後: 起点が 0 から 2 なら、上の半分の指し先の無い SetFilePointer の答え。他の起点は最後のエラーを変えずに HFILE_ERROR @test(sake::guests lfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `move_pointer` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hfile, Offset, SeekOrigin)) -> Result<Reply, End>)]
fn llseek(ctx: &mut Ctx<'_, '_, Kernel32>, (file, offset, origin): (Hfile, Offset, SeekOrigin)) -> Result<Reply, End> {
    if origin.0 > LAST_ORIGIN {
        return Ok(Reply::Return(HFILE_ERROR));
    }
    move_pointer(ctx, "_llseek", (Handle(file.0), offset, Va::new(0), origin))
}

/// 今の位置へ書く (`_lwrite` と `_hwrite`)。
///
/// # 契約
/// - 拒む: `resize` と `transfer` の拒むもの
/// - 後: 長さ 0 はファイルの長さを今の位置にして 0、他は書いた数。失敗は HFILE_ERROR @test(sake::guests lfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `resize` か `transfer` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, (Hfile, Va, DataLength)) -> Result<Reply, End>)]
fn write(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, (file, buffer, bytes): (Hfile, Va, DataLength)) -> Result<Reply, End> {
    if bytes.0 == 0 {
        return resize(ctx, api, file.0, Report::Returned);
    }
    transfer(ctx, api, Asked { handle: Handle(file.0), buffer, len: bytes.0 }, Access::Read, Report::Returned)
}

/// 今の位置から読む。
///
/// # 契約
/// - 拒む: `transfer` の拒むもの
/// - 後: `transfer` の答え (読んだ数、失敗は HFILE_ERROR) @test(sake::guests lfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `transfer` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hfile, Va, DataLength)) -> Result<Reply, End>)]
fn lread(ctx: &mut Ctx<'_, '_, Kernel32>, (file, buffer, bytes): (Hfile, Va, DataLength)) -> Result<Reply, End> {
    transfer(ctx, "_lread", Asked { handle: Handle(file.0), buffer, len: bytes.0 }, Access::Write, Report::Returned)
}

/// 今の位置から読む (`_lread` と同じ)。
///
/// # 契約
/// - 拒む: `transfer` の拒むもの
/// - 後: `transfer` の答え (読んだ数、失敗は HFILE_ERROR) @test(sake::guests lfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `transfer` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hfile, Va, DataLength)) -> Result<Reply, End>)]
fn hread(ctx: &mut Ctx<'_, '_, Kernel32>, (file, buffer, bytes): (Hfile, Va, DataLength)) -> Result<Reply, End> {
    transfer(ctx, "_hread", Asked { handle: Handle(file.0), buffer, len: bytes.0 }, Access::Write, Report::Returned)
}

/// 今の位置へ書く。
///
/// # 契約
/// - 拒む: [`write`] の拒むもの
/// - 後: [`write`] の答え (書いた数、失敗は HFILE_ERROR) @test(sake::guests lfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`write`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hfile, Va, DataLength)) -> Result<Reply, End>)]
fn lwrite(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Hfile, Va, DataLength)) -> Result<Reply, End> {
    write(ctx, "_lwrite", args)
}

/// 今の位置へ書く (`_lwrite` と同じ)。
///
/// # 契約
/// - 拒む: [`write`] の拒むもの
/// - 後: [`write`] の答え (書いた数、失敗は HFILE_ERROR) @test(sake::guests lfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`write`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hfile, Va, DataLength)) -> Result<Reply, End>)]
fn hwrite(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Hfile, Va, DataLength)) -> Result<Reply, End> {
    write(ctx, "_hwrite", args)
}

#[cfg(kani)]
mod proofs;
