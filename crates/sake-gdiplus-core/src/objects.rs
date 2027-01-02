//! ゲストにポインタで渡す物の表の引き方と、渡し方。どの種類の表にも使う。

use sake_ordered::BTreeMap;
use sake_winapi::portable::HandleOut;
use sake_vector::real::Real;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::GdiplusCase;
use sake_gdiplus_rules::numbering::next_handle;
use sake_gdiplus_rules::status::Status;

/// 写しを作る関数が一度に受け取る点の数の上限 (256 MiB)。これより多い点の写しを GDI+ が確保できるかは、そのときの空きで決まる。
pub const MOST_POINTS: usize = 0x0200_0000;

/// 状態の番号を返す答え。最後のエラーは変えない。
#[must_use]
pub const fn answer(status: Status) -> Answer {
    Answer::new(status.code())
}

/// ゲストの INT を最も近い REAL に直す。
#[must_use]
pub fn whole(value: u32) -> Real {
    Real::from_int(value.cast_signed())
}

/// NULL を受け取らないポインタ `pointers` の確かめ。`running` は GDI+ が起きているか。
///
/// # 契約
/// - 後: 起きていなければ GdiplusNotInitialized、起きていてどれかが NULL なら InvalidParameter、他は `None` @test(sake_gdiplus_core::matrix::calls::tests::any_calls_match_the_model)
#[must_use]
pub fn refused(running: bool, pointers: &[Va]) -> Option<Status> {
    if !running {
        Some(Status::NotInitialized)
    } else if pointers.iter().any(|pointer| pointer.get() == 0) {
        Some(Status::InvalidParameter)
    } else {
        None
    }
}

/// ポインタ `handle` の物。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject` で止まる
/// - 後: NULL なら InvalidParameter、他はその物 @test(sake_gdiplus_core::matrix::calls::tests::any_calls_match_the_model)
pub fn held<T>(table: &BTreeMap<u32, T>, handle: u32) -> Result<Result<&T, Status>, Halt> {
    if handle == 0 {
        return Ok(Err(Status::InvalidParameter));
    }
    match table.get(&handle) {
        Some(object) => Ok(Ok(object)),
        None => Err(Halt::Refused(GdiplusCase::UnknownObject.into())),
    }
}

/// ポインタ `handle` の物を書き換えるために借りる。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject` で止まる
/// - 後: NULL なら InvalidParameter、他はその物 @test(sake_gdiplus_core::matrix::calls::tests::any_calls_match_the_model)
pub fn held_mut<T>(table: &mut BTreeMap<u32, T>, handle: u32) -> Result<Result<&mut T, Status>, Halt> {
    if handle == 0 {
        return Ok(Err(Status::InvalidParameter));
    }
    match table.get_mut(&handle) {
        Some(object) => Ok(Ok(object)),
        None => Err(Halt::Refused(GdiplusCase::UnknownObject.into())),
    }
}

/// 並びを渡す呼び出しの引数。
#[derive(Clone, Copy, Debug)]
pub struct Listed {
    /// 描く先。
    pub graphics: u32,
    /// 筆かペン。
    pub tool: u32,
    /// 並びの番地。
    pub at: Va,
    /// 並びの数。
    pub count: i32,
}

impl Listed {
    /// 並びの数。
    ///
    /// # 契約
    /// - 後: 描く先か道具か番地が 0 か、数が 1 より少なければ InvalidParameter @proptest(sake_gdiplus_core::objects::tests::a_list_needs_every_part)
    pub fn items(&self) -> Result<usize, Status> {
        let present = self.graphics != 0 && self.tool != 0 && self.at.get() != 0;
        usize::try_from(self.count).ok().filter(|count| present && *count > 0).ok_or(Status::InvalidParameter)
    }
}

/// これまでに `made` 個の物を渡したときの、次に渡すポインタと、それを渡した後の数。
///
/// # 契約
/// - 後: 番号が尽きれば `None`、他はまだ渡していないポインタ @kani(gdiplus_matrix_handles_differ)
#[must_use]
pub const fn upcoming(made: u32) -> Option<(u32, u32)> {
    match (next_handle(made), made.checked_add(1)) {
        (Some(handle), Some(next)) => Some((handle, next)),
        (None, _) | (_, None) => None,
    }
}

/// 物を渡す先: これまでに渡した数と、その種類の表。
pub struct Shelf<'a, T> {
    /// これまでに渡した物の数。
    pub made: &'a mut u32,
    /// その種類の表。
    pub table: &'a mut BTreeMap<u32, T>,
}

/// 32 ビットの行の [`give_to`]。ポインタを 4 バイトで書く。
///
/// # 契約
/// - 後: [`give_to`] と同じ @test(sake_gdiplus_core::matrix::calls::tests::any_calls_match_the_model)
pub fn give<T>(shelf: Shelf<'_, T>, guest: &mut Guest<'_>, object: T, out: Va) -> Result<Answer, Halt> {
    give_to(shelf, guest, object, HandleOut::narrow(out))
}

/// 新しい物 `object` を表に加え、ポインタを `out` へ書く。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut` で止まる
/// - 後: ポインタを書いて Ok。書けなければ access violation で、物は作らない @test(sake_gdiplus_core::matrix::calls::tests::any_calls_match_the_model)
pub fn give_to<T>(shelf: Shelf<'_, T>, guest: &mut Guest<'_>, object: T, out: HandleOut) -> Result<Answer, Halt> {
    let Some((handle, next)) = upcoming(*shelf.made) else { return Err(Halt::Refused(GdiplusCase::ObjectsRunOut.into())) };
    guest.write(out.at(), &out.encoded(handle))?;
    *shelf.made = next;
    shelf.table.insert(handle, object);
    Ok(answer(Status::Ok))
}

/// 物を作れなかった関数の答え: NULL を `out` へ書いて `status`。
///
/// # 契約
/// - 後: NULL を書いて `status`。書けなければ access violation @test(sake_gdiplus_core::path::calls::tests::a_listed_path_is_refused_in_order)
pub fn give_nothing(guest: &mut Guest<'_>, status: Status, out: Va) -> Result<Answer, Halt> {
    give_nothing_to(guest, status, HandleOut::narrow(out))
}

/// [`give_nothing`] と同じで、`out` の幅の NULL を書く。
///
/// # 契約
/// - 拒む: 書けなければ access violation
/// - 後: NULL を書いて `status` @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn give_nothing_to(guest: &mut Guest<'_>, status: Status, out: HandleOut) -> Result<Answer, Halt> {
    guest.write(out.at(), &out.encoded(0))?;
    Ok(answer(status))
}

/// ゲストの `at` から `N` 個の 32 ビットの値を順に読む。
///
/// # 契約
/// - 拒む: 触れられなければ access violation
/// - 後: 読んだ値 @test(sake_gdiplus_core::matrix::calls::tests::any_calls_match_the_model)
pub fn words<const N: usize>(guest: &mut Guest<'_>, at: Va) -> Result<[u32; N], Halt> {
    let mut found = [0; N];
    let mut next = at;
    for word in &mut found {
        *word = u32::from_le_bytes(guest.read::<4>(next)?);
        next = next.wrapping_add(4);
    }
    Ok(found)
}

/// ゲストの `rows` から `count` 個の、32 ビットの値 `N` 個の組を順に全て読む。
///
/// # 契約
/// - 拒む: 組が [`MOST_POINTS`] より多ければ `ManyPoints`、触れられなければ access violation
/// - 後: 読んだ組の並び @test(sake_gdiplus_core::objects::tests::rows_reads_every_word_in_order)
pub fn rows<const N: usize>(guest: &mut Guest<'_>, rows: Va, count: usize) -> Result<Vec<[u32; N]>, Halt> {
    if count > MOST_POINTS {
        return Err(Halt::Refused(GdiplusCase::ManyPoints.into()));
    }
    let mut copy = Vec::new();
    let mut at = rows;
    for _ in 0..count {
        let row = words::<N>(guest, at)?;
        at = row.iter().fold(at, |next, _| next.wrapping_add(4));
        copy.push(row);
    }
    Ok(copy)
}

#[cfg(test)]
mod tests;
