//! IDirect3DDevice9::CreateQuery と IDirect3DQuery9 の方法。
//!
//! 実機 (guest/d3d9query.golden):
//! - 答えは閉じたときに出来ている。一度も開閉していないクエリの答えは 0xDD のバイトの並び。
//! - 隠れた面を数えるクエリは、開いてから閉じるまでに描いた三角形の画素を、重なりも含めて数える。塗る色やアルファの混ぜ方には依らず、
//!   面の消去と ColorFill は数えない。開き直すと 0 から数え、開かずに閉じると 0。
//! - 二つの旗を一緒に渡すと、開き直してすぐに閉じたのと同じで、数は 0。
//! - MEMORYPRESSURE の追い出したバイト数と効率の悪さの段は、機械の様子で変わる。
//! - 答えの大きさより長く求めると、求めた長さまで書く。実機の後ろの分は実機の作業領域の残りで決まりが無く、ここでは 0。短ければ初めの分だけ。

use sake_core::end::Broken;
use sake_num::host_len;
use sake_winapi::args::{ComObject, DataLength, Flags, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Asked, Clock, Counting, Query};
use crate::common::lives::retain;
use crate::common::table::Table;
use crate::common::{D3D_OK, NOTAVAILABLE};
use crate::d3d9::calling::{Calling, NewChild, device, device_mut, kind, kind_mut, raise_words, refused, stopped, write_words};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::object::{Kind, Private};
use crate::d3d9::tally::Unwritten;

#[cfg(test)]
mod tests;

/// S_FALSE (答えはまだ出来ていない)。
const S_FALSE: u32 = 1;
/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;
/// 答えの後ろの 0 を一度に書くバイト数。
const PAGE: usize = 0x1000;

/// クエリを閉じるときの時計を借りる状態。
pub struct Issuing<'a> {
    /// オブジェクトの表。
    pub objects: &'a mut Table<Kind, Private>,
    /// 今の時計。
    pub clock: Clock,
}

/// クエリ `this`。
fn query(objects: &Table<Kind, Private>, this: u32) -> Result<&Query, Halt> {
    let Kind::Query(query) = kind(objects, this)? else {
        return Err(refused(D3d9Case::NotQuery));
    };
    Ok(query)
}

/// IDirect3DDevice9::CreateQuery。
pub struct CreateQuery;

impl Operation for CreateQuery {
    type Args = (ComObject, ValueType, Va);
    type State<'a> = Calling<'a>;
    type Ask = NewChild;
    type Next = Va;

    /// IDirect3DDevice9::CreateQuery。
    ///
    /// # 契約
    /// - 拒む: 装置でなければ止まる
    /// - 後: 作れる種類で出力先があれば、クエリを作る頼み。作れない種類なら何も書かず D3DERR_NOTAVAILABLE、出力先が NULL なら作れるかの答えだけ @test(tests::a_query_is_made_only_when_it_can_be)
    fn start(state: Calling<'_>, (this, kind, out): Self::Args) -> Result<Step<NewChild, Va>, Halt> {
        device(state.objects, this.0)?;
        let Some(asked) = Asked::from_word(kind.0) else {
            return Ok(Step::Done(Answer::new(NOTAVAILABLE)));
        };
        if out.get() == 0 {
            return Ok(Step::Done(Answer::new(D3D_OK)));
        }
        let made = NewChild { api: "IDirect3DDevice9::CreateQuery", device: this.0, kind: Kind::Query(Query::new(this.0, asked)) };
        Ok(Step::Ask(made, out))
    }

    fn resume(mut state: Calling<'_>, out: Va, made: u32) -> Result<Step<NewChild, Va>, Halt> {
        write_words(&mut state.guest, out, &[made])?;
        Ok(Step::Done(Answer::new(D3D_OK)))
    }
}

/// IDirect3DQuery9::GetDevice。
///
/// # 契約
/// - 拒む: クエリでなければ止まる
/// - 後: 参照を増やした装置を書いて D3D_OK。書けない出力先ならアクセス違反の例外 @test(tests::the_device_comes_with_a_reference)
/// - 失敗: 変えうる objects — 書いた後で参照の数があふれて止まる
pub fn get_query_device(state: Calling<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let device = query(objects, this.0)?.device();
    raise_words(&mut guest, out, &[device])?;
    retain(objects, device).map_err(stopped)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DQuery9::GetType。
///
/// # 契約
/// - 拒む: クエリでなければ止まる
/// - 後: 種類の語 @test(tests::a_query_reports_its_type_and_size)
pub fn get_query_type(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(query(state.objects, this.0)?.asked().word()))
}

/// IDirect3DQuery9::GetDataSize。
///
/// # 契約
/// - 拒む: クエリでなければ止まる
/// - 後: 種類の答えのバイト数 @test(tests::a_query_reports_its_type_and_size)
pub fn get_query_data_size(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(query(state.objects, this.0)?.asked().size()))
}

/// IDirect3DQuery9::Issue。
///
/// # 契約
/// - 拒む: クエリでなければ止まる
/// - 後: いつも D3D_OK。D3DISSUE_BEGIN があれば開き直し (隠れた面の数は 0 から)、続けて D3DISSUE_END があれば閉じて答えが出来る。どちらも無ければ何も変えない @test(tests::an_issued_query_counts_what_was_drawn)
/// - 失敗: 変えうる objects — 数え始めた後でクエリが見つからずに止まる
pub fn issue(state: Issuing<'_>, (this, flags): (ComObject, Flags)) -> Result<Answer, Halt> {
    let Issuing { objects, clock } = state;
    let (this, flags) = (this.0, flags.0);
    let found = query(objects, this)?;
    let (owner, counting) = (found.device(), found.counting(flags));
    let counted = &mut device_mut(objects, owner)?.counting;
    if counting == Counting::Restart {
        counted.insert(this, 0);
    }
    let drawn = if Query::ends(flags) { counted.remove(&this) } else { None };
    let Kind::Query(query) = kind_mut(objects, this)? else {
        return Err(refused(D3d9Case::NotQuery));
    };
    query.issue(flags, drawn, clock);
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DQuery9::GetData。
///
/// # 契約
/// - 拒む: クエリでなければ止まる
/// - 後: 開いていれば何も書かず S_FALSE (MEMORYPRESSURE なら E_FAIL)。他は [`Query::answer`] と後ろの 0 を `length` バイトだけ書いて D3D_OK。書けない出力先ならアクセス違反の例外。旗は答えを変えない @test(tests::an_issued_query_counts_what_was_drawn) @test(tests::a_long_answer_is_padded_with_zeroes)
pub fn get_query_data(state: Calling<'_>, (this, out, length, _flags): (ComObject, Va, DataLength, Flags)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let query = query(objects, this.0)?;
    let Some(known) = query.answer() else {
        return Ok(Answer::new(if query.asked() == Asked::Pressure { E_FAIL } else { S_FALSE }));
    };
    // 長さはゲストの決める値なので、後ろの 0 は一ページずつ書き、書けない所で例外にする。
    let (mut to, mut part) = (Unwritten { at: out.get(), left: length.0 }, known);
    while to.left != 0 {
        part.truncate(host_len(to.left));
        guest.write(Va::new(to.at), &part)?;
        let wrote = u32::try_from(part.len()).map_err(|_| Halt::Broken(Broken::State("答えの一度に書く長さが 32 ビットを超える")))?;
        to = to.after(wrote);
        part = vec![0; PAGE];
    }
    Ok(Answer::new(D3D_OK))
}
