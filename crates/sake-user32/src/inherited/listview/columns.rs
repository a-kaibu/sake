//! 列を問う・消す (LVM_GETCOLUMN・LVM_DELETECOLUMN) と、表示の順 (LVM_GETCOLUMNORDERARRAY・LVM_SETCOLUMNORDERARRAY)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{TRUE, unsupported};
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_user32_core::listview::column_query::{self, Removal, Report, Wanted};

use super::{API, header, state::state_of, text};
use crate::cases::User32Case;
use crate::{Encoding, User};

/// 列の数が `count` なら、表示の順の列の番号を `into` に書いて TRUE。数が違えば何も書かず FALSE (guest/listorder.golden)。列を全て
/// 消した一覧は、数 0 の問いに何も書かず TRUE (guest/listcolumns.golden)。
pub(super) fn order_array(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, count: u32, into: u32) -> Result<Reply, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let order = list.order.columns();
    if u32::try_from(order.len()) != Ok(count) {
        return Ok(Reply::Return(0));
    }
    if order.is_empty() {
        return Ok(Reply::Return(TRUE));
    }
    let bytes: Vec<u8> = order.iter().flat_map(|column| column.to_le_bytes()).collect();
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(into), &bytes).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    Ok(Reply::Return(TRUE))
}

/// 列の数が `count` なら、`from` の列の番号を左からの順にして TRUE。数が違えば何も変えず FALSE (guest/listorder.golden)。
pub(super) fn set_order_array(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, count: u32, from: u32) -> Result<Reply, End> {
    let len = state_of(ctx.dll_mut(), hwnd)?.order.columns().len();
    if u32::try_from(len) != Ok(count) || len == 0 {
        return Ok(Reply::Return(0));
    }
    let mut wanted = Vec::with_capacity(len);
    let mut at = from;
    for _ in 0..len {
        match ctx.read_or_raise::<u32>(Va::new(at))? {
            Ok(column) => wanted.push(column),
            Err(reply) => return Ok(reply),
        }
        at = at.wrapping_add(4);
    }
    // 並べ替えでない並びを置いた答えは一通りに決まるまで測っていない。
    let set = state_of(ctx.dll_mut(), hwnd)?.order.set(&wanted).ok_or(unsupported(API, User32Case::ListItemForm))?;
    Ok(Reply::Return(u32::from(set)))
}

/// 求められた欄なら、その値を `at` に書く。
fn word(ctx: &mut Ctx<'_, '_, User>, at: u32, value: Option<u32>) -> Result<(), End> {
    let Some(value) = value else { return Ok(()) };
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(at), &value.to_le_bytes()).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    Ok(())
}

/// LVM_GETCOLUMN: mask の欄を LVCOLUMN に書いて TRUE。無い列は何も書かず FALSE。
///
/// # 契約
/// - 拒む: [`column_query::report`] の拒むものと [`text::write`] の拒むもの、書けない LVCOLUMN なら `End`
/// - 後: 求めた欄を書いて TRUE @test(sake::guests listcolumns::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 一部の欄を書いた後で止まる
pub(super) fn get(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, index: u32, (lparam, encoding): (u32, Encoding)) -> Result<Reply, End> {
    let [mask, _, _, buffer, room] = match ctx.read_or_raise::<[u32; 5]>(Va::new(lparam))? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let wanted = Wanted { columns: &list.columns, order: &list.order, index, mask };
    let Some(Report { format, width, text: heading, subitem, image, order }) = column_query::report(wanted).map_err(|case| unsupported(API, case))? else {
        return Ok(Reply::Return(0));
    };
    let heading = heading.map(<[u16]>::to_vec);
    // fmt、cx、iSubItem、iImage、iOrder は LVCOLUMN の二、三、六、七、八つ目の語。
    let fields = [(lparam.wrapping_add(4), format), (lparam.wrapping_add(8), width), (lparam.wrapping_add(20), subitem), (lparam.wrapping_add(24), image), (lparam.wrapping_add(28), order)];
    for (at, value) in fields {
        word(ctx, at, value)?;
    }
    if let Some(heading) = heading {
        text::write(ctx, &heading, buffer, room, encoding)?;
    }
    Ok(Reply::Return(TRUE))
}

/// LVM_DELETECOLUMN: 列を消して見出しを置き直し TRUE。無い列は FALSE。
///
/// # 契約
/// - 拒む: [`header::recolumned`] の拒むものなら `End`
/// - 後: [`column_query::remove`] の通り @test(sake::guests listcolumns::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列を消した後で止まる
pub(super) fn delete(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, index: u32) -> Result<Reply, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let removal = Removal { columns: &mut list.columns, order: &mut list.order, rows: &mut list.rows };
    if !column_query::remove(removal, index) {
        return Ok(Reply::Return(0));
    }
    header::recolumned(ctx, hwnd)?;
    Ok(Reply::Return(TRUE))
}
