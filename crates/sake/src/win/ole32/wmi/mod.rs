//! WMI: 場所を探す物 (IWbemLocator)・名前の空間への接続 (IWbemServices)・クラスのインスタンスの列挙 (IEnumWbemClassObject)・
//! インスタンス (IWbemClassObject)。答える機械の姿は [`machine`]。
//!
//! 全て Windows 実機 (guest/wmi.golden) で測った。
//! - 接続と列挙は WMI のサービスの代理で、参照の数え方と主な面の答えは他と同じだが、IUnknown は別のポインタになる。
//! - 場所を探す物を作るごと、つなぐごと、列挙するごとに新しいオブジェクトになる。
//! - 列挙の Next は、プロセスで最初に渡したインスタンスのときだけ最後のエラーを ERROR_SXS_KEY_NOT_FOUND にする (二つ目からは
//!   変えない)。終わりは WBEM_S_FALSE で、渡した数に 0 を書き、インスタンスの出力先には書かない。

mod machine;
#[cfg(kani)]
mod proofs;
pub mod vtables;

use sake_save::Save;
use crate::win::args::{ComObject, Flags, Millis, Number};
use self::machine::Class;
use crate::end::End;
use crate::guest::{Va, len32};
use crate::text::Wide;
use crate::win::{Reply, state};
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::Ole32Case;
use crate::win::companions::Deed;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ole32::{Ole32, bstr};
use crate::win::ole32::com::{Counted, IID_IUNKNOWN, Interface, S_OK, com_out, guid};

/// WBEM_S_FALSE (列挙の終わり)。
const WBEM_S_FALSE: u32 = 1;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// WBEM_INFINITE (Next が待つ時間)。
const FOREVER: u32 = u32::MAX;
/// WBEM_FLAG_RETURN_IMMEDIATELY と WBEM_FLAG_FORWARD_ONLY。
const FORWARD: u32 = 0x30;
/// 名前を読む上限 (UTF-16 の単位)。
const NAME_LIMIT: usize = 256;

/// WMI のオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum Thing {
    /// 場所を探す物。
    #[save(1)]
    Locator,
    /// root\cimv2 への接続。
    #[save(2)]
    Services,
    /// クラスのインスタンスの列挙。
    #[save(3)]
    Rows {
        /// クラス。
        #[save(1)]
        class: Class,
        /// 一つだけのインスタンスを渡したか。
        #[save(2)]
        passed: bool,
    },
    /// インスタンス。
    #[save(4)]
    Row(#[save(1)] Class),
}

/// WMI のオブジェクトの全て。
#[derive(Debug, Default, Save)]
pub(super) struct Wmi {
    /// 区画の番地からオブジェクトへ。
    #[save(1)]
    things: Counted<Thing>,
    /// インスタンスを渡したことがあるか。
    #[save(2)]
    passed_any: bool,
}

impl Wmi {
    /// 参照の残るオブジェクトが無いか。
    ///
    /// # 契約
    /// - 後: 全てのオブジェクトを放してあれば真 @test(sake::guests wmimods::the_default_host_matches_windows)
    pub(super) const fn is_empty(&self) -> bool {
        self.things.counted_none()
    }
}

/// IID_IWbemLocator。
const IID_LOCATOR: [u8; 16] = guid(0xDC12_A687, 0x737F, 0x11CF, [0x88, 0x4D, 0x00, 0xAA, 0x00, 0x4B, 0x2E, 0x24]);
/// IID_IWbemServices。
const IID_SERVICES: [u8; 16] = guid(0x9556_DC99, 0x828C, 0x11CF, [0xA3, 0x7E, 0x00, 0xAA, 0x00, 0x32, 0x40, 0xC7]);
/// IID_IEnumWbemClassObject。
const IID_ROWS: [u8; 16] = guid(0x0279_47E1, 0xD731, 0x11CE, [0xA3, 0x57, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01]);
/// IID_IWbemClassObject。
const IID_ROW: [u8; 16] = guid(0xDC12_A681, 0x737F, 0x11CF, [0x88, 0x4D, 0x00, 0xAA, 0x00, 0x4B, 0x2E, 0x24]);

/// 尋ねた IID へのオブジェクトの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    /// 自分のポインタ。
    Itself,
    /// 答えない。
    Refused,
    /// 測っていない IID か、代理の IUnknown (別のポインタ)。
    Unmeasured,
}

impl Thing {
    /// 主なインターフェイスの IID。
    ///
    /// # 契約
    /// - 後: 種類の IID @kani(ole32_wmi_faces)
    const fn iid(self) -> [u8; 16] {
        match self {
            Thing::Locator => IID_LOCATOR,
            Thing::Services => IID_SERVICES,
            Thing::Rows { .. } => IID_ROWS,
            Thing::Row(_) => IID_ROW,
        }
    }

    /// 仮想関数の表。
    ///
    /// # 契約
    /// - 後: 種類の表 @test(sake::guests wmi::the_default_host_matches_windows)
    const fn interface(self) -> &'static Interface {
        match self {
            Thing::Locator => &vtables::IWBEMLOCATOR,
            Thing::Services => &vtables::IWBEMSERVICES,
            Thing::Rows { .. } => &vtables::IENUMWBEMCLASSOBJECT,
            Thing::Row(_) => &vtables::IWBEMCLASSOBJECT,
        }
    }

    /// `iid` への答え。
    ///
    /// # 契約
    /// - 拒む: WMI の四つと IUnknown の他の IID、代理 (接続と列挙) の IUnknown は `Unmeasured`
    /// - 後: 自分の IID と、代理でない物の IUnknown は `Itself`。WMI の他の三つは `Refused` @test(sake::guests wmi::the_default_host_matches_windows) @kani(ole32_wmi_faces)
    ///
    /// 篩型で絞らない: IID はどのバイト列でも (比べるだけ)
    fn face(self, iid: [u8; 16]) -> Face {
        if iid == self.iid() {
            return Face::Itself;
        }
        match (self, iid) {
            (Thing::Locator | Thing::Row(_), IID_IUNKNOWN) => Face::Itself,
            (_, IID_LOCATOR | IID_SERVICES | IID_ROWS | IID_ROW) => Face::Refused,
            _ => Face::Unmeasured,
        }
    }
}

/// `this` の WMI のオブジェクト。
///
/// # 契約
/// - 拒む: WMI のオブジェクトでないポインタなら `api` の `End`
/// - 後: その種類と状態 @test(sake::guests wmi::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn thing(ctx: &Ctx<'_, '_, Ole32>, api: &'static str, this: u32) -> Result<Thing, End> {
    ctx.dll().wmi.things.counted_value(this).ok_or(unsupported(api, Ole32Case::WmiNotObject))
}

/// 参照 1 の新しいオブジェクト。
///
/// # 契約
/// - 拒む: 区画を作れなければ `End`
/// - 後: 新しい区画のポインタ @test(sake::guests wmi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表に載せるだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, Thing) -> Result<u32, End>)]
fn make(ctx: &mut Ctx<'_, '_, Ole32>, thing: Thing) -> Result<u32, End> {
    let addr = ctx.com_object(thing.interface())?;
    ctx.dll_mut().wmi.things.counted_insert(addr, thing);
    Ok(addr)
}

/// 場所を探す物を作り、`iid` のポインタを引く (CoCreateInstance の作り手)。
///
/// # 契約
/// - 拒む: 測っていない IID、区画を作れなければ `End`
/// - 後: 答えない IID なら `None` (物は残らない)。他は参照 1 の新しい物 @test(sake::guests wmi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: IID はどのバイト列でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, [u8; 16]) -> Result<Option<u32>, End>)]
pub(super) fn activate(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, iid: [u8; 16]) -> Result<Option<u32>, End> {
    match Thing::Locator.face(iid) {
        Face::Itself => make(ctx, Thing::Locator).map(Some),
        Face::Refused => Ok(None),
        Face::Unmeasured => Err(unsupported(api, Ole32Case::WmiInterface)),
    }
}

/// 引数の名前 `text` を読む。
///
/// # 契約
/// - 拒む: NULL、読めないか 256 単位より長い文字列なら `api` の `End`
/// - 後: 終わりの 0 の前までの文字列 @test(sake::guests wmi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32) -> Result<Wide, End>)]
fn name(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, text: u32) -> Result<Wide, End> {
    match abi::read_wide(ctx.process(), ctx.env(), Va::new(text), NAME_LIMIT).or_fault()? {
        Ok(Some(text)) => Ok(text),
        Ok(None) | Err(_) => Err(unsupported(api, Ole32Case::UnreadableText)),
    }
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: WMI のオブジェクトでないポインタ、読めない IID、測っていない IID ([`Thing::face`])、書けない出力先なら `End`
/// - 後: 答える IID なら自分のポインタを書いて参照を増やし S_OK。答えなければ NULL を書いて E_NOINTERFACE。最後のエラーは変えない @test(sake::guests wmi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn query_interface(ctx: &mut Ctx<'_, '_, Ole32>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IWbemLocator::QueryInterface";
    let thing = thing(ctx, API, this.0)?;
    let wanted = super::activate::read_guid(ctx, API, iid.get())?;
    let (found, answer) = match thing.face(wanted) {
        Face::Itself => {
            ctx.dll_mut().wmi.things.counted_add(this.0)?;
            (this.0, S_OK)
        }
        Face::Refused => (0, E_NOINTERFACE),
        Face::Unmeasured => return Err(unsupported(API, Ole32Case::WmiInterface)),
    };
    com_out(ctx.process(), ctx.env(), API, out.get(), &found.to_le_bytes())?;
    Ok(Reply::Return(answer))
}

/// IUnknown::AddRef。
///
/// # 契約
/// - 拒む: WMI のオブジェクトでないポインタなら `End`
/// - 後: 参照を一つ増やし、増やした後の数。最後のエラーは変えない @test(sake::guests wmi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject,)) -> Result<Reply, End>)]
fn add_ref(ctx: &mut Ctx<'_, '_, Ole32>, (this,): (ComObject,)) -> Result<Reply, End> {
    thing(ctx, "IWbemLocator::AddRef", this.0)?;
    Ok(Reply::Return(ctx.dll_mut().wmi.things.counted_add(this.0)?))
}

/// IUnknown::Release。
///
/// # 契約
/// - 拒む: WMI のオブジェクトでないポインタなら `End`
/// - 後: 参照を一つ減らして残りの数。0 になれば区画を空ける。最後のエラーは変えない @test(sake::guests wmi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 忘れた後で区画を空ける途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject,)) -> Result<Reply, End>)]
fn release(ctx: &mut Ctx<'_, '_, Ole32>, (this,): (ComObject,)) -> Result<Reply, End> {
    thing(ctx, "IWbemLocator::Release", this.0)?;
    let (refs, removed) = ctx.dll_mut().wmi.things.counted_release(this.0)?;
    if removed.is_some() {
        ctx.free_com_object(this.0)?;
    }
    Ok(Reply::Return(refs))
}

/// IWbemLocator::ConnectServer。
///
/// # 契約
/// - 拒む: 場所を探す物でないポインタ、0 でない利用者・パスワード・地域・旗・権限・文脈、読めない道、この機械の root\cimv2 でない道、書けない出力先なら `End`
/// - 後: 新しい接続を書いて S_OK。最後のエラーは 0 @test(sake::guests wmi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 接続を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va, Va, Va, Va, Flags, Va, Va, Va)) -> Result<Reply, End>)]
fn connect_server(ctx: &mut Ctx<'_, '_, Ole32>, (this, path, user, password, locale, flags, authority, context, out): (ComObject, Va, Va, Va, Va, Flags, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IWbemLocator::ConnectServer";
    if thing(ctx, API, this.0)? != Thing::Locator {
        return Err(unsupported(API, Ole32Case::WmiNotObject));
    }
    if [user.get(), password.get(), locale.get(), flags.0, authority.get(), context.get()] != [0; 6] {
        return Err(unsupported(API, Ole32Case::WmiCredentials));
    }
    if !machine::is_namespace(&name(ctx, API, path.get())?) {
        return Err(unsupported(API, Ole32Case::WmiNamespace));
    }
    ctx.parts().1.deeds.mark(Deed::Antimalware);
    hand_out(ctx, API, Thing::Services, out)
}

/// `thing` を新しく作って `out` に書き、最後のエラーを 0 にして S_OK を返す。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, Thing, Va) -> Result<Reply, End>)]
fn hand_out(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, thing: Thing, out: Va) -> Result<Reply, End> {
    let made = make(ctx, thing)?;
    com_out(ctx.process(), ctx.env(), api, out.get(), &made.to_le_bytes())?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(S_OK))
}

/// 代理の権利を CoSetProxyBlanket で置けるか。
///
/// # 契約
/// - 後: `proxy` が WMI の接続なら真 @test(sake::guests wmi::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
pub(super) fn is_connection(ctx: &Ctx<'_, '_, Ole32>, proxy: u32) -> bool {
    ctx.dll().wmi.things.counted_value(proxy) == Some(Thing::Services)
}

/// IWbemServices::CreateInstanceEnum。
///
/// # 契約
/// - 拒む: 接続でないポインタ、0 と 0x30 の他の旗、NULL でない文脈、読めないか答えられないクラス ([`Class::named`])、書けない出力先なら `End`
/// - 後: クラスのインスタンスの新しい列挙を書いて S_OK。最後のエラーは 0 @test(sake::guests wmi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列挙を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va, Flags, Va, Va)) -> Result<Reply, End>)]
fn create_instance_enum(ctx: &mut Ctx<'_, '_, Ole32>, (this, class, flags, context, out): (ComObject, Va, Flags, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IWbemServices::CreateInstanceEnum";
    if thing(ctx, API, this.0)? != Thing::Services {
        return Err(unsupported(API, Ole32Case::WmiNotObject));
    }
    if !matches!(flags.0, 0 | FORWARD) || context.get() != 0 {
        return Err(unsupported(API, Ole32Case::WmiEnumerationForm));
    }
    let class = Class::named(&name(ctx, API, class.get())?).ok_or(unsupported(API, Ole32Case::WmiClass))?;
    hand_out(ctx, API, Thing::Rows { class, passed: false }, out)
}

/// IEnumWbemClassObject::Next。
///
/// # 契約
/// - 拒む: 列挙でないポインタ、限りなく待って一つ受け取る形 (-1 と 1) の他、書けない出力先なら `End`
/// - 後: 残っていればインスタンスと数 1 を書いて S_OK (プロセスで最初のインスタンスなら最後のエラーは ERROR_SXS_KEY_NOT_FOUND)、
///   終わりなら数 0 だけを書いて WBEM_S_FALSE @test(sake::guests wmi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — インスタンスを作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Millis, Number, Va, Va)) -> Result<Reply, End>)]
fn next(ctx: &mut Ctx<'_, '_, Ole32>, (this, timeout, many, out, returned): (ComObject, Millis, Number, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IEnumWbemClassObject::Next";
    let Thing::Rows { class, passed } = thing(ctx, API, this.0)? else { return Err(unsupported(API, Ole32Case::WmiNotObject)) };
    if timeout.0 != FOREVER || many.0 != 1 {
        return Err(unsupported(API, Ole32Case::WmiNextForm));
    }
    if passed {
        com_out(ctx.process(), ctx.env(), API, returned.get(), &0u32.to_le_bytes())?;
        return Ok(Reply::Return(WBEM_S_FALSE));
    }
    let made = make(ctx, Thing::Row(class))?;
    com_out(ctx.process(), ctx.env(), API, out.get(), &made.to_le_bytes())?;
    com_out(ctx.process(), ctx.env(), API, returned.get(), &1u32.to_le_bytes())?;
    let wmi = &mut ctx.dll_mut().wmi;
    wmi.things.counted_put(this.0, Thing::Rows { class, passed: true })?;
    if !core::mem::replace(&mut wmi.passed_any, true) {
        ctx.set_last_error(WinError::SXS_KEY_NOT_FOUND)?;
    }
    Ok(Reply::Return(S_OK))
}

/// `text` の新しい BSTR。
///
/// # 契約
/// - 拒む: ヒープから取れないか書けなければ `api` の `End`
/// - 後: `text` を UTF-16 で持つ BSTR の番地 @test(sake::guests wmi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
fn string(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, text: &str) -> Result<u32, End> {
    let refused = || unsupported(api, Ole32Case::HeapExhausted);
    let contents: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let bytes = len32(contents.len()).ok_or(refused())?;
    let size = bstr::byte_room(bytes).ok_or(refused())?;
    let block = ctx.heap_alloc(size)?.ok_or(refused())?;
    bstr::fill(ctx, sake_geom::Span { start: block, len: bytes }, Some(contents))?.ok_or(state("取ったブロックに書けない"))
}

/// VT_BSTR。
const VT_BSTR: u16 = 8;

/// IWbemClassObject::Get。
///
/// # 契約
/// - 拒む: インスタンスでないポインタ、0 でない旗、NULL の値の出力先、NULL でない型と由来の出力先、読めないか答えられない項目 ([`Class::property`])、書けない出力先なら `End`
/// - 後: 項目の値の新しい BSTR を VT_BSTR の VARIANT に書いて (他の欄は 0) S_OK。最後のエラーは 0 @test(sake::guests wmi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字列を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va, Flags, Va, Va, Va)) -> Result<Reply, End>)]
fn get(ctx: &mut Ctx<'_, '_, Ole32>, (this, property, flags, value, kind, flavor): (ComObject, Va, Flags, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IWbemClassObject::Get";
    let Thing::Row(class) = thing(ctx, API, this.0)? else { return Err(unsupported(API, Ole32Case::WmiNotObject)) };
    if flags.0 != 0 || value.get() == 0 || kind.get() != 0 || flavor.get() != 0 {
        return Err(unsupported(API, Ole32Case::WmiGetForm));
    }
    let text = class.property(&name(ctx, API, property.get())?).ok_or(unsupported(API, Ole32Case::WmiProperty))?;
    let string = string(ctx, API, text)?;
    let mut variant = [0; 16];
    let [kind0, kind1, _, _, _, _, _, _, text0, text1, text2, text3, ..] = &mut variant;
    [*kind0, *kind1] = VT_BSTR.to_le_bytes();
    [*text0, *text1, *text2, *text3] = string.to_le_bytes();
    com_out(ctx.process(), ctx.env(), API, value.get(), &variant)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(S_OK))
}
