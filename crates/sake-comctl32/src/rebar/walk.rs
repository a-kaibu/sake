//! 帯を並べ直した後の、親への知らせと子の移動を一歩ずつ進める。

use super::*;
use sake_comctl32_core::rebar::{Change, Notice};

/// SWP_NOZORDER | SWP_NOACTIVATE、と SWP_NOMOVE を足したもの。
const PLACING: u32 = 0x0014;
const SIZING: u32 = 0x0016;

/// 進んでいる並べ直し。
#[derive(Debug, Save)]
pub struct Walk {
    /// 帯。
    hwnd: u32,
    /// する歩み。
    steps: Vec<Step>,
    /// 次の歩みの番号。
    next: usize,
    /// 終わったときの答え。
    answer: u32,
}

/// 帯 `hwnd` を並べ直し、終わったら `answer`。
///
/// # 契約
/// - 拒む: 状態の無い帯か、歩みの拒むものなら `End`
/// - 後: 幅と高さを覚えて歩みを始める @test(sake::guests rebar::the_default_host_matches_windows) @test(sake::guests rebar6::the_default_host_matches_windows)
pub(super) fn arrange(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, sized: bool, answer: u32) -> Result<Reply, End> {
    let seen = seen(ctx, hwnd)?;
    let width = rebar::client_width(seen.window, seen.style);
    let bar = held(ctx.dll_mut(), hwnd)?;
    // 欲しい幅より広い帯は測っていない。
    if !bar.fits(width) {
        return Err(unsupported(API, Comctl32Case::RebarMessage));
    }
    let placed = bar.place(width);
    let height = rebar::height(&placed);
    let change = Change { height: height != bar.height, resize: rebar::outer_height(height, seen.style) != rebar::tall(seen.window) };
    // 自分の SetWindowPos の WM_SIZE は、幅も高さも変わらない。
    if sized && width == bar.laid && !change.height && !change.resize {
        return Ok(Reply::Return(answer));
    }
    let steps = bar.steps(&placed, change);
    bar.laid = width;
    bar.height = height;
    step(ctx, Walk { hwnd, steps, next: 0, answer })
}

/// 次の歩み。
///
/// # 契約
/// - 拒む: 構造体を置けないか、状態の無い帯なら `End`
/// - 後: 歩みの呼び出し。歩みが無ければ答え @test(sake::guests rebar::the_default_host_matches_windows)
fn step(ctx: &mut Ctx<'_, '_, Comctl32>, mut walk: Walk) -> Result<Reply, End> {
    let Some(&step) = walk.steps.get(walk.next) else {
        return Ok(Reply::Return(walk.answer));
    };
    walk.next = walk.next.wrapping_add(1);
    let seen = seen(ctx, walk.hwnd)?;
    let notice = Notice { from: walk.hwnd, id: seen.id };
    let bar = held(ctx.dll_mut(), walk.hwnd)?;
    let (words, band) = match step {
        Step::Resize => {
            let [width, height] = rebar::outer_size(seen.window, bar.height, seen.style);
            return user32(ctx, "SetWindowPos", vec![walk.hwnd, 0, 0, 0, width, height, SIZING], Stage::Stepped(walk));
        }
        Step::HeightChange => (rebar::height_change(notice).to_vec(), None),
        Step::AutoBreak(index) => {
            let band = bar.bands.get(sake::guest::host_len(index)).ok_or(unsupported(API, Comctl32Case::RebarMessage))?;
            (rebar::auto_break(notice, index, band).to_vec(), None)
        }
        Step::ChildSize(index) => {
            let placed = bar.place(bar.laid);
            let placed = placed.get(sake::guest::host_len(index)).ok_or(unsupported(API, Comctl32Case::RebarMessage))?;
            (rebar::child_size(notice, index, placed).to_vec(), Some(index))
        }
    };
    let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    let header = crate::sheet::block_of(ctx, API, &bytes)?;
    user32(ctx, "SendMessageW", vec![seen.parent, WM_NOTIFY, seen.id, header], Stage::Sent { walk, header, band })
}

/// WM_NOTIFY。
const WM_NOTIFY: u32 = 0x004E;
/// NMREBARCHILDSIZE の中の rcChild の位置。
const CHILD_RECT: u32 = 20;

/// 呼んだ関数が `result` を返した後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 次の歩みの拒むものなら `End`
/// - 後: RBN_CHILDSIZE の後は、親が返した rcChild に子を置く @test(sake::guests rebar::the_default_host_matches_windows)
pub(crate) fn resumed(ctx: &mut Ctx<'_, '_, Comctl32>, stage: Stage, result: u32) -> Result<Reply, End> {
    match stage {
        Stage::Defaulted => Ok(Reply::Return(result)),
        Stage::Notified => Ok(Reply::Return(0)),
        Stage::Stepped(walk) => step(ctx, walk),
        Stage::Sent { walk, header, band: None } => {
            ctx.heap_return(header, "帯の知らせの構造体")?;
            step(ctx, walk)
        }
        Stage::Sent { walk, header, band: Some(index) } => {
            let rect = match ctx.read_or_raise::<[u32; 4]>(Va::new(header.wrapping_add(CHILD_RECT)))? {
                Ok(rect) => rect,
                Err(reply) => return Ok(reply),
            };
            ctx.heap_return(header, "RBN_CHILDSIZE の NMREBARCHILDSIZE")?;
            let child = held(ctx.dll_mut(), walk.hwnd)?.bands.get(sake::guest::host_len(index)).ok_or(unsupported(API, Comctl32Case::RebarMessage))?.child;
            let [left, top, right, bottom] = rect;
            let [x, y, width, height] = rebar::placing(Rect { left, top, right, bottom });
            user32(ctx, "SetWindowPos", vec![child, 0, x, y, width, height, PLACING], Stage::Stepped(walk))
        }
    }
}
