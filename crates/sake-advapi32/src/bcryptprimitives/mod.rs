//! bcryptprimitives の `ProcessPrng`。Rust の実行時がハッシュの種を取る (rg.exe)。
//!
//! 乱数の源は `CryptGenRandom` と同じ番号の SHA-1 で、番号の範囲を分けて、二つが同じ並びにならないようにする。

use sake::end::End;
use sake::guest::Ptr;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, TRUE, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::portable::SizeT;
use sake_save::Save;

pub mod cases;

use cases::BcryptprimitivesCase;

/// bcryptprimitives の状態 (プロセスごと)。
#[derive(Debug, Default, Save)]
pub struct Bcryptprimitives {
    /// 今までに渡した乱数の塊の数。
    #[save(1)]
    randoms: u64,
}

sake::win::leaf::leaf!(Bcryptprimitives, Bcryptprimitives);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

static APIS: [Api; 1] = [api!(Bcryptprimitives, "ProcessPrng", portable process_prng)];

impl sake::win::ctx::SetsLastError for Bcryptprimitives {}

/// `CryptGenRandom` の番号と重ならない番号の始まり。
const FIRST: u64 = 1 << 63;

/// `ProcessPrng(入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: 書けない入れ物なら `End`
/// - 後: 大きさのバイトの乱数を書いて TRUE (大きさ 0 は番地を見ない。最後のエラーは変えない) @test(sake::guests prng::the_default_host_matches_windows) @test(sake::guests x64prng::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる。乱数の番号は書けた後で進める
fn process_prng(ctx: &mut Ctx<'_, '_, Bcryptprimitives>, (buffer, SizeT(length)): (Ptr, SizeT)) -> Result<Reply, End> {
    const API: &str = "ProcessPrng";
    let unwritable = || unsupported(API, BcryptprimitivesCase::UnwritableRandom);
    // 4 GiB 以上の大きさを書ける入れ物は、この番地の空間に無い。
    let length = u32::try_from(length).map_err(|_| unwritable())?;
    let (bytes, taken) = crate::crypt::random_bytes(sake::guest::host_len(length), FIRST.wrapping_add(ctx.dll().randoms));
    if !bytes.is_empty() {
        let buffer = buffer.near().ok_or_else(unwritable)?;
        if abi::write_bytes(ctx.process(), ctx.env(), buffer, &bytes).or_fault()?.is_err() {
            return Err(unwritable());
        }
    }
    ctx.dll_mut().randoms = ctx.dll().randoms.wrapping_add(taken);
    Ok(Reply::Return(TRUE))
}
