//! 機械の名前 (kernel32 の `GetComputerNameA`・`GetComputerNameW`・`GetComputerNameExW`)。
//!
//! sake の機械の名前はいつも同じ [`NAME`]。Windows 実機 (guest/wideenv.golden の computer.*) で測った規則: 大きさは文字の数で
//! 渡し、終わりの 0 も収まれば書いて、0 を含まない長さを大きさの所へ書く。最後のエラーは成功でも ERROR_ENVVAR_NOT_FOUND に
//! なる。足りなければ入れ物には書かず、0 を含めた要る大きさを
//! 書いて FALSE と ERROR_BUFFER_OVERFLOW。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::Number;
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::Kernel32;

#[cfg(kani)]
mod proofs;

/// 機械の名前の関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "GetComputerNameA", get_computer_name_a),
    api!(Kernel32, "GetComputerNameW", get_computer_name_w),
    api!(Kernel32, "GetComputerNameExW", portable get_computer_name_ex_w),
];

/// sake の機械の名前。
pub const NAME: [u8; 4] = *b"SAKE";
/// 名前の長さ (0 を含まない)。
const NAME_LEN: u32 = 4;
const _: () = assert!(NAME.len() == 4, "NAME_LEN は名前の長さ");

/// 大きさ `size` 文字の入れ物に名前と終わりの 0 が収まるかと、大きさの所へ書く値。
///
/// # 契約
/// - 後: 名前の長さより大きければ (収まる, 名前の長さ)、他は (収まらない, 0 を含めた長さ) @kani(computer_name_answer) @test(sake::guests wideenv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはゲストの値で、u32 の全ての値をとる
const fn answer(size: u32) -> (bool, u32) {
    if size > NAME_LEN { (true, NAME_LEN) } else { (false, NAME_LEN.saturating_add(1)) }
}

/// `size` の指す、呼び出し元の入れ物の大きさ。
///
/// # 契約
/// - 拒む: 読めなければ例外の返事
/// - 後: 指し先の語 @test(sake::guests wideenv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 例外を配る途中で止まる
///
/// 篩型で絞らない: 番地はゲストが決める
fn given_size(ctx: &mut Ctx<'_, '_, Kernel32>, size: Va) -> Result<Result<u32, Reply>, End> {
    Ok(ctx.read_or_raise::<[u8; 4]>(size)?.map(u32::from_le_bytes))
}

/// 終わりの 0 を含む、UTF-16 の名前のバイト。
///
/// # 契約
/// - 後: [`NAME`] の各バイトを 2 バイトにして 0 の単位を足したもの @test(sake::guests wideenv::the_default_host_matches_windows)
fn wide_name() -> Vec<u8> {
    NAME.into_iter().chain([0]).flat_map(|byte| u16::from(byte).to_le_bytes()).collect()
}

/// 機械の名前 `text` (終わりの 0 を含むバイト) を `buffer` へ書く。
///
/// # 契約
/// - 拒む: 大きさを読めないか、書けなければ例外
/// - 後: 収まれば名前と 0 を書いて長さを `size` へ書き、TRUE と ERROR_ENVVAR_NOT_FOUND。収まらなければ要る大きさを `size` へ書いて FALSE と ERROR_BUFFER_OVERFLOW @test(sake::guests wideenv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, Va, &[u8]) -> Result<Reply, End>)]
fn computer_name(ctx: &mut Ctx<'_, '_, Kernel32>, buffer: Va, size: Va, text: &[u8]) -> Result<Reply, End> {
    let given = match given_size(ctx, size)? {
        Ok(given) => given,
        Err(reply) => return Ok(reply),
    };
    let (fits, told) = answer(given);
    if fits && let Err(reply) = ctx.write_or_raise(buffer, text)? {
        return Ok(reply);
    }
    if let Err(reply) = ctx.write_or_raise(size, &told.to_le_bytes())? {
        return Ok(reply);
    }
    if fits { ctx.fail(WinError::ENVVAR_NOT_FOUND, TRUE) } else { ctx.fail(WinError::BUFFER_OVERFLOW, FALSE) }
}

/// # 契約
/// - 拒む: [`computer_name`] の拒むもの
/// - 後: ANSI のバイトの [`computer_name`] @test(sake::guests wideenv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va)) -> Result<Reply, End>)]
fn get_computer_name_a(ctx: &mut Ctx<'_, '_, Kernel32>, (buffer, size): (Va, Va)) -> Result<Reply, End> {
    let text: Vec<u8> = NAME.into_iter().chain([0]).collect();
    computer_name(ctx, buffer, size, &text)
}

/// # 契約
/// - 拒む: [`computer_name`] の拒むもの
/// - 後: UTF-16 のバイトの [`computer_name`] @test(sake::guests wideenv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va)) -> Result<Reply, End>)]
fn get_computer_name_w(ctx: &mut Ctx<'_, '_, Kernel32>, (buffer, size): (Va, Va)) -> Result<Reply, End> {
    let text = wide_name();
    computer_name(ctx, buffer, size, &text)
}

/// ホストの名前を尋ねる COMPUTER_NAME_FORMAT (NetBIOS・DNS のホスト名と、それぞれの Physical)。ドメインを含む形は測っていない。
const HOST_FORMATS: [u32; 4] = [0, 1, PHYSICAL, 5];
/// ComputerNamePhysicalNetBIOS。これより前の形は、クラスタの仮の名前も答える形。
const PHYSICAL: u32 = 4;

/// `GetComputerNameExW`。`GetComputerNameW` と違い、足りなければ ERROR_MORE_DATA。
///
/// # 契約
/// - 拒む: ホストの名前でない形は扱わない。大きさを読めないか、書けなければ例外
/// - 後: 名前と 0 が収まれば書いて長さを `size` へ書き TRUE (Physical でない形は最後のエラーを ERROR_ENVVAR_NOT_FOUND にする)。収まらないか入れ物が NULL なら、0 を含めた大きさを `size` へ書いて FALSE と ERROR_MORE_DATA @test(sake::guests computernameex::the_default_host_matches_windows) @test(sake::guests x64computernameex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Number, Va, Va)) -> Result<Reply, End>)]
fn get_computer_name_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (format, buffer, size): (Number, Va, Va)) -> Result<Reply, End> {
    if !HOST_FORMATS.contains(&format.0) {
        return Err(unsupported("GetComputerNameExW", Kernel32Case::ComputerNameFormat));
    }
    let given = match given_size(ctx, size)? {
        Ok(given) => given,
        Err(reply) => return Ok(reply),
    };
    let (fits, told) = answer(given);
    let fits = fits && buffer.get() != 0;
    let told = if fits { told } else { NAME_LEN.saturating_add(1) };
    if fits {
        let text = wide_name();
        if let Err(reply) = ctx.write_or_raise(buffer, &text)? {
            return Ok(reply);
        }
    }
    if let Err(reply) = ctx.write_or_raise(size, &told.to_le_bytes())? {
        return Ok(reply);
    }
    if !fits {
        ctx.fail(WinError::MORE_DATA, FALSE)
    } else if format.0 < PHYSICAL {
        // Physical でない形は、GetComputerNameW と同じに成功でも最後のエラーを置く (guest/computernameex.golden)。
        ctx.fail(WinError::ENVVAR_NOT_FOUND, TRUE)
    } else {
        Ok(Reply::Return(TRUE))
    }
}
