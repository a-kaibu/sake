//! comctl32 が自分のウィンドウの中に作るコントロールと、知らせの要らない置き直し (Windows 実機 guest/comboex.golden)。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_geom::{Point, Rect};
use sake_user32_core::selection::Selection;

use crate::control::{Control, Kind, SystemClass};
use crate::dialog::{Shape, insert};
use crate::{Family, Hwnd, Role, User};

/// ComboBoxEx32 の中のコンボボックスの様式 (WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | CBS_NOINTEGRALHEIGHT |
/// CBS_OWNERDRAWFIXED | CBS_DROPDOWNLIST)。
const COMBO: u32 = 0x5600_0413;
/// その中の Edit の様式 (WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | ES_AUTOHSCROLL)。
const EDIT: u32 = 0x5400_0080;

/// 作った中のコントロール。
#[derive(Clone, Copy, Debug)]
pub struct Inner {
    /// コンボボックス。
    pub combo: Hwnd,
    /// その子の Edit。
    pub edit: Hwnd,
}

/// 付け替える子と次の親。
#[derive(Clone, Copy, Debug)]
pub struct Adoption {
    /// 子。
    pub child: Hwnd,
    /// 次の親。
    pub parent: Hwnd,
}

/// ウィンドウ `outer` の子のコンボボックスと、その子の Edit を大きさ 0 で作る。番号は `outer` のもの。作成のメッセージは送らない。
///
/// # 契約
/// - 拒む: 子でない `outer` は内部の不変条件の違反、[`insert`] の拒むもの
/// - 後: 二つのウィンドウ @test(sake::guests comboex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — コンボボックスを作った後で止まる
pub fn inner_combo(ctx: &mut Ctx<'_, '_, User>, outer: Hwnd) -> Result<Inner, End> {
    let window = ctx.dll().window(outer.0).ok_or(state("コンボボックスを入れるウィンドウが無い"))?;
    let (instance, client, family) = (window.instance, window.client(), window.family);
    let Family::Child { id, .. } = family else {
        return Err(state("コンボボックスを入れるウィンドウが子でない"));
    };
    let origin = Rect { left: client.left, top: client.top, right: client.left, bottom: client.top };
    let shape = |class, style, parent, kind| Shape {
        class, style, ex_style: 0, window: origin, client: origin, text: sake::text::Wide::default(),
        family: Family::Child { parent, id },
        role: Role::Control(Control { extended: true, ..Control::new(kind, 0) }),
    };
    let list = Box::new(sake_user32_core::control::list::List::new(false));
    let combo = insert(ctx, instance, shape(SystemClass::ComboBox, COMBO, outer, Kind::ComboBox { list, dropped: 0 }))?;
    let kind = Kind::Edit { multiline: false, in_combo: false, selection: Selection::default() };
    let edit = insert(ctx, instance, shape(SystemClass::Edit, EDIT, combo, kind))?;
    Ok(Inner { combo, edit })
}

/// 子 `child` を、親のクライアント座標の長方形 `rect` に置く。枠は無く、メッセージは送らない。
///
/// # 契約
/// - 拒む: 子でないウィンドウか、置けない座標は内部の不変条件の違反
/// - 後: 長方形とクライアントが `rect` で、子孫も一緒に動く @test(sake::guests comboex::the_default_host_matches_windows)
pub fn seat(ctx: &mut Ctx<'_, '_, User>, child: Hwnd, rect: Rect<i32>) -> Result<(), End> {
    let Some(Family::Child { parent, .. }) = ctx.dll().window(child.0).map(|window| window.family) else {
        return Err(state("置く子が無い"));
    };
    let base = ctx.dll().window(parent.0).ok_or(state("置く子の親が無い"))?.client();
    let target = rect.moved(Point { x: base.left, y: base.top }).ok_or(state("置く先が 32 ビットを超えた"))?;
    let (user, surfaces, _) = crate::needs::surfaces(ctx);
    user.windows.place(surfaces, child, target, target).ok_or(state("子を置けない"))
}

/// 子 `child` を `parent` の子にする。親のクライアントからの位置は保ち、メッセージは送らない。
///
/// # 契約
/// - 拒む: 動かした座標が 32 ビットを超えれば内部の不変条件の違反
/// - 後: `parent` の子の並びの先頭 @test(sake::guests comboex::the_default_host_matches_windows)
pub fn adopt(ctx: &mut Ctx<'_, '_, User>, Adoption { child, parent }: Adoption) -> Result<(), End> {
    let (user, surfaces, _) = crate::needs::surfaces(ctx);
    crate::reparent::moved(user, surfaces, child, parent)
}
