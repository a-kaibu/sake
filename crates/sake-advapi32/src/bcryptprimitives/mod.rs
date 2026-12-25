//! bcryptprimitives の `ProcessPrng`。Rust の実行時がハッシュの種を取る (rg.exe)。
//!
//! 乱数の源は `CryptGenRandom` と同じ番号の SHA-1 で、番号の範囲を分けて、二つが同じ並びにならないようにする。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, TRUE, api, unsupported};
use sake::win::args::Capacity;
use sake::win::ctx::Ctx;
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

static APIS: [Api; 1] = [api!(Bcryptprimitives, "ProcessPrng", process_prng)];

impl sake::win::ctx::SetsLastError for Bcryptprimitives {}

/// `CryptGenRandom` の番号と重ならない番号の始まり。
const FIRST: u64 = 1 << 63;

/// `ProcessPrng(入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: 書けない入れ物なら `End`
/// - 後: 大きさのバイトの乱数を書いて TRUE (大きさ 0 は番地を見ない。最後のエラーは変えない) @test(sake::guests prng::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる。乱数の番号は書けた後で進める
fn process_prng(ctx: &mut Ctx<'_, '_, Bcryptprimitives>, (buffer, length): (Va, Capacity)) -> Result<Reply, End> {
    const API: &str = "ProcessPrng";
    let (bytes, taken) = crate::crypt::random_bytes(sake::guest::host_len(length.0), FIRST.wrapping_add(ctx.dll().randoms));
    if abi::write_bytes(ctx.process(), ctx.env(), buffer, &bytes).or_fault()?.is_err() {
        return Err(unsupported(API, BcryptprimitivesCase::UnwritableRandom));
    }
    ctx.dll_mut().randoms = ctx.dll().randoms.wrapping_add(taken);
    Ok(Reply::Return(TRUE))
}
