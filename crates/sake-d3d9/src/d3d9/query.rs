//! クエリ (IDirect3DQuery9): 作れる種類、開いて閉じる順、答えの中身。
//!
//! 実機 (guest/d3d9query.golden):
//! - 答えは閉じたときに出来ている。一度も開閉していないクエリの答えは 0xDD のバイトの並び。
//! - 隠れた面を数えるクエリは、開いてから閉じるまでに描いた三角形の画素を、重なりも含めて数える。塗る色やアルファの混ぜ方には依らず、
//!   面の消去と ColorFill は数えない。開き直すと 0 から数え、開かずに閉じると 0。
//! - 二つの旗を一緒に渡すと、開き直してすぐに閉じたのと同じで、数は 0。
//! - MEMORYPRESSURE の追い出したバイト数と効率の悪さの段は、機械の様子で変わる。
//! - 答えの大きさより長く求めると、求めた長さまで書く。実機の後ろの分は実機の作業領域の残りで決まりが無く、ここでは 0。短ければ初めの分だけ。

use super::chain::lend;
use super::object::{Kind, give_child};
use super::{D3D_OK, D3d9};
use sake_d3d9_core::common::NOTAVAILABLE;
use sake_d3d9_core::d3d9::query::{Asked, Clock, Counting, Query};
use sake_d3d9_core::d3d9::tally::Unwritten;
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::args::{ComObject, DataLength, Flags, ValueType};
use sake::win::ctx::Ctx;
use sake_kernel32::clock::{PERFORMANCE_FREQUENCY, performance_count};
use sake::win::state;

/// S_FALSE (答えはまだ出来ていない)。
const S_FALSE: u32 = 1;
/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;
/// 答えの後ろの 0 を一度に書くバイト数。
const PAGE: usize = 0x1000;

/// IDirect3DDevice9::CreateQuery。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先か、尽きた資源なら `End`
/// - 後: 参照 1 の新しいクエリで D3D_OK。装置の参照が一つ増える。作れない種類なら何も書かず D3DERR_NOTAVAILABLE、出力先が NULL なら作れるかの答えだけ @test(sake::guests d3d9query::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — オブジェクトを作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ValueType, Va)) -> Result<Reply, End>)]
pub(super) fn create_query(ctx: &mut Ctx<'_, '_, D3d9>, (this, kind, out): (ComObject, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::CreateQuery";
    ctx.dll().device(API, this.0)?;
    let Some(asked) = Asked::from_word(kind.0) else {
        return Ok(Reply::Return(NOTAVAILABLE));
    };
    if out.get() == 0 {
        return Ok(Reply::Return(D3D_OK));
    }
    give_child(ctx, API, this.0, Kind::Query(Query::new(this.0, asked)), out.get())
}

/// IDirect3DQuery9::GetDevice。
///
/// # 契約
/// - 拒む: クエリでなければ `End`
/// - 後: 参照を増やした装置を書いて D3D_OK。書けない出力先ならアクセス違反の例外 @test(sake::guests d3d9query::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 書いた後で参照の数があふれて止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_query_device(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DQuery9::GetDevice";
    let device = ctx.dll().query(API, this.0)?.device();
    lend(ctx, API, device, out.get())
}

/// IDirect3DQuery9::GetType。
///
/// # 契約
/// - 拒む: クエリでなければ `End`
/// - 後: 種類の語 @test(sake::guests d3d9query::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_query_type(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().query("IDirect3DQuery9::GetType", this.0)?.asked().word()))
}

/// IDirect3DQuery9::GetDataSize。
///
/// # 契約
/// - 拒む: クエリでなければ `End`
/// - 後: 種類の答えのバイト数 @test(sake::guests d3d9query::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_query_data_size(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().query("IDirect3DQuery9::GetDataSize", this.0)?.asked().size()))
}

/// IDirect3DQuery9::Issue。
///
/// # 契約
/// - 拒む: クエリでなければ `End`
/// - 後: いつも D3D_OK。D3DISSUE_BEGIN があれば開き直し (隠れた面の数は 0 から)、続けて D3DISSUE_END があれば閉じて答えが出来る。どちらも無ければ何も変えない @test(sake::guests d3d9query::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 数え始めた後でクエリが見つからずに止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Flags)) -> Result<Reply, End>)]
pub(super) fn issue(ctx: &mut Ctx<'_, '_, D3d9>, (this, flags): (ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DQuery9::Issue";
    let (this, flags) = (this.0, flags.0);
    let clock = Clock { now: performance_count(ctx.now()), frequency: PERFORMANCE_FREQUENCY };
    let query = ctx.dll().query(API, this)?;
    let (device, counting) = (query.device(), query.counting(flags));
    let counted = &mut ctx.dll_mut().device_mut(API, device)?.counting;
    if counting == Counting::Restart {
        counted.insert(this, 0);
    }
    let drawn = if Query::ends(flags) { counted.remove(&this) } else { None };
    ctx.dll_mut().query_mut(API, this)?.issue(flags, drawn, clock);
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DQuery9::GetData。
///
/// # 契約
/// - 拒む: クエリでなければ `End`
/// - 後: 開いていれば何も書かず S_FALSE (MEMORYPRESSURE なら E_FAIL)。他は [`Query::answer`] と後ろの 0 を `length` バイトだけ書いて D3D_OK。書けない出力先ならアクセス違反の例外。旗は答えを変えない @test(sake::guests d3d9query::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(super) fn get_query_data(ctx: &mut Ctx<'_, '_, D3d9>, (this, out, length, _flags): (ComObject, Va, DataLength, Flags)) -> Result<Reply, End> {
    let query = ctx.dll().query("IDirect3DQuery9::GetData", this.0)?;
    let Some(known) = query.answer() else {
        return Ok(Reply::Return(if query.asked() == Asked::Pressure { E_FAIL } else { S_FALSE }));
    };
    // 長さはゲストの決める値なので、後ろの 0 は一ページずつ書き、書けない所で例外にする。
    let (mut to, mut part) = (Unwritten { at: out.get(), left: length.0 }, known);
    while to.left != 0 {
        part.truncate(host_len(to.left));
        if let Err(raised) = ctx.write_or_raise(Va::new(to.at), &part)? {
            return Ok(raised);
        }
        let wrote = u32::try_from(part.len()).map_err(|_| state("答えの一度に書く長さが 32 ビットを超える"))?;
        to = to.after(wrote);
        part = vec![0; PAGE];
    }
    Ok(Reply::Return(D3D_OK))
}
