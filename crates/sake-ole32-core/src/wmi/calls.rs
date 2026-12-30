//! WMI のインターフェイスの方法。

use sake_save::Save;
use sake_winapi::args::{ComObject, Flags, Millis, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use super::machine::{is_namespace, named};
use super::{Class, Face, Thing, Wmi, face};
use crate::cases::Ole32Case;
use crate::guid::calls::S_OK;
use crate::taskbar::Free;

mod get;
pub use get::{Filling, Get};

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
/// RPC_C_AUTHN_WINNT。
const AUTHENTICATION_NTLM: u32 = 10;
/// RPC_C_AUTHN_LEVEL_CALL と RPC_C_IMP_LEVEL_IMPERSONATE (どちらも 3)。
const LEVEL: u32 = 3;

/// 方法が借りるもの。
pub struct Instruments<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// WMI のオブジェクト。
    pub wmi: &'a mut Wmi,
}

/// WMI のオブジェクトの区画か、ヒープのブロックを取る頼み。答えは番地 (取れないブロックは `None`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WmiAsk {
    /// このオブジェクトの仮想関数の表を持つ区画を作る。
    Make(Thing),
    /// この大きさのヒープのブロックを取る。
    Block(u32),
}

impl Ask for WmiAsk {
    type Reply = Option<u32>;
}

fn refused(case: Ole32Case) -> Halt {
    Halt::Refused(case.into())
}

/// `out` へ `bytes` を書く。NULL か書けなければ扱わない使い方。
fn put(guest: &mut Guest<'_>, out: Va, bytes: &[u8]) -> Result<(), Halt> {
    if out.get() == 0 {
        return Err(refused(Ole32Case::NullOrUnwritableOut));
    }
    refuse_fault(guest.write(out, bytes), Ole32Case::NullOrUnwritableOut)
}

/// 引数の名前を読む。NULL、読めないか 256 単位より長い文字列は扱わない使い方。
fn name(guest: &mut Guest<'_>, at: Va) -> Result<Vec<u16>, Halt> {
    refuse_fault(guest.wide_string(at, NAME_LIMIT), Ole32Case::UnreadableText)?.ok_or(refused(Ole32Case::UnreadableText))
}

/// 単位の並びの、ASCII だけの文字列。
fn ascii(units: &[u16]) -> Option<Vec<u8>> {
    units.iter().map(|unit| u8::try_from(*unit).ok().filter(u8::is_ascii)).collect()
}

/// `IUnknown::QueryInterface(自分, IID, 出力先)`。
///
/// # 契約
/// - 拒む: WMI のオブジェクトでないポインタ、読めない IID、測っていない IID ([`face`])、書けない出力先は `Unsupported`
/// - 後: 答える IID なら自分のポインタを書いて参照を増やし S_OK。答えなければ NULL を書いて E_NOINTERFACE。最後のエラーは変えない @test(sake::guests wmi::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn query_interface(mut state: Instruments<'_>, (this, iid, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let thing = state.wmi.thing(this.0).map_err(refused)?;
    let wanted = refuse_fault(state.guest.read::<16>(iid), Ole32Case::UnreadableGuid)?;
    let (found, answer) = match face(thing, wanted) {
        Face::Itself => {
            state.wmi.retain(this.0)?;
            (this.0, S_OK)
        }
        Face::Refused => (0, E_NOINTERFACE),
        Face::Unmeasured => return Err(refused(Ole32Case::WmiInterface)),
    };
    put(&mut state.guest, out, &found.to_le_bytes())?;
    Ok(Answer::new(answer))
}

/// `IUnknown::AddRef(自分)`。
///
/// # 契約
/// - 拒む: WMI のオブジェクトでないポインタは `Unsupported`
/// - 後: 参照を一つ増やし、増やした後の数。最後のエラーは変えない @test(sake::guests wmi::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn add_ref(state: Instruments<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(state.wmi.retain(this.0)?))
}

/// 区画を返し終えた。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Freed;

/// `IUnknown::Release(自分)`。
///
/// # 契約
/// - 拒む: WMI のオブジェクトでないポインタは `Unsupported`
/// - 後: 参照を一つ減らして残りの数。0 になれば区画を返す。最後のエラーは変えない @test(sake::guests wmi::the_default_host_matches_windows)
pub struct Release;

impl Operation for Release {
    type Args = (ComObject,);
    type State<'a> = Instruments<'a>;
    type Ask = Free;
    type Next = Freed;

    fn start(state: Self::State<'_>, (this,): Self::Args) -> Result<Step<Free, Freed>, Halt> {
        Ok(match state.wmi.drop_one(this.0).map_err(refused)? {
            Some(left) => Step::Done(Answer::new(left.get())),
            None => Step::Ask(Free(this.0), Freed),
        })
    }

    fn resume(_: Self::State<'_>, Freed: Freed, (): ()) -> Result<Step<Free, Freed>, Halt> {
        Ok(Step::Done(Answer::new(0)))
    }
}

/// 作った区画を渡す出力先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Handed {
    thing: Thing,
    out: u32,
}

impl Handed {
    /// 作った区画 `made` を覚えて出力先に書き、最後のエラーを 0 にして S_OK。
    fn hand_out(self, mut state: Instruments<'_>, made: Option<u32>) -> Result<Answer, Halt> {
        let made = made.ok_or(refused(Ole32Case::HeapExhausted))?;
        state.wmi.insert(made, self.thing);
        put(&mut state.guest, Va::new(self.out), &made.to_le_bytes())?;
        Ok(Answer::fail(WinError::SUCCESS, S_OK))
    }

    const fn asked(self) -> Step<WmiAsk, Handed> {
        Step::Ask(WmiAsk::Make(self.thing), self)
    }
}

/// `IWbemLocator::ConnectServer(自分, 道, 利用者, パスワード, 地域, 旗, 権限, 文脈, 出力先)`。
///
/// # 契約
/// - 拒む: 場所を探す物でないポインタ、0 でない利用者・パスワード・地域・旗・権限・文脈、読めない道、この機械の root\cimv2 でない道、書けない出力先は `Unsupported`
/// - 後: 新しい接続を書いて S_OK。最後のエラーは 0 @test(sake::guests wmi::the_default_host_matches_windows)
pub struct ConnectServer;

impl Operation for ConnectServer {
    type Args = (ComObject, Va, Va, Va, Va, Flags, Va, Va, Va);
    type State<'a> = Instruments<'a>;
    type Ask = WmiAsk;
    type Next = Handed;

    fn start(mut state: Self::State<'_>, (this, path, user, password, locale, flags, authority, context, out): Self::Args) -> Result<Step<WmiAsk, Handed>, Halt> {
        if state.wmi.thing(this.0).map_err(refused)? != Thing::Locator {
            return Err(refused(Ole32Case::WmiNotObject));
        }
        if [user.get(), password.get(), locale.get(), flags.0, authority.get(), context.get()] != [0; 6] {
            return Err(refused(Ole32Case::WmiCredentials));
        }
        if !ascii(&name(&mut state.guest, path)?).is_some_and(|path| is_namespace(&path)) {
            return Err(refused(Ole32Case::WmiNamespace));
        }
        Ok(Handed { thing: Thing::Services, out: out.get() }.asked())
    }

    fn resume(state: Self::State<'_>, next: Handed, made: Option<u32>) -> Result<Step<WmiAsk, Handed>, Halt> {
        next.hand_out(state, made).map(Step::Done)
    }
}

/// `IWbemServices::CreateInstanceEnum(自分, クラス, 旗, 文脈, 出力先)`。
///
/// # 契約
/// - 拒む: 接続でないポインタ、0 と 0x30 の他の旗、NULL でない文脈、読めないか答えられないクラス、書けない出力先は `Unsupported`
/// - 後: クラスのインスタンスの新しい列挙を書いて S_OK。最後のエラーは 0 @test(sake::guests wmi::the_default_host_matches_windows)
pub struct CreateInstanceEnum;

impl Operation for CreateInstanceEnum {
    type Args = (ComObject, Va, Flags, Va, Va);
    type State<'a> = Instruments<'a>;
    type Ask = WmiAsk;
    type Next = Handed;

    fn start(mut state: Self::State<'_>, (this, class, flags, context, out): Self::Args) -> Result<Step<WmiAsk, Handed>, Halt> {
        if state.wmi.thing(this.0).map_err(refused)? != Thing::Services {
            return Err(refused(Ole32Case::WmiNotObject));
        }
        if !matches!(flags.0, 0 | FORWARD) || context.get() != 0 {
            return Err(refused(Ole32Case::WmiEnumerationForm));
        }
        let class = ascii(&name(&mut state.guest, class)?).and_then(|name| named(&name)).ok_or(refused(Ole32Case::WmiClass))?;
        Ok(Handed { thing: Thing::Rows { class, passed: false }, out: out.get() }.asked())
    }

    fn resume(state: Self::State<'_>, next: Handed, made: Option<u32>) -> Result<Step<WmiAsk, Handed>, Halt> {
        next.hand_out(state, made).map(Step::Done)
    }
}

/// 渡すインスタンスを作っている列挙。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Passing {
    this: u32,
    class: Class,
    out: u32,
    returned: u32,
}

/// `IEnumWbemClassObject::Next(自分, 待つ時間, 数, 出力先, 渡した数の出力先)`。
///
/// # 契約
/// - 拒む: 列挙でないポインタ、限りなく待って一つ受け取る形 (-1 と 1) の他、書けない出力先は `Unsupported`
/// - 後: 残っていればインスタンスと数 1 を書いて S_OK (プロセスで最初のインスタンスなら最後のエラーは ERROR_SXS_KEY_NOT_FOUND)、
///   終わりなら数 0 だけを書いて WBEM_S_FALSE @test(sake::guests wmi::the_default_host_matches_windows)
pub struct Next;

impl Operation for Next {
    type Args = (ComObject, Millis, Number, Va, Va);
    type State<'a> = Instruments<'a>;
    type Ask = WmiAsk;
    type Next = Passing;

    fn start(mut state: Self::State<'_>, (this, timeout, many, out, returned): Self::Args) -> Result<Step<WmiAsk, Passing>, Halt> {
        let Thing::Rows { class, passed } = state.wmi.thing(this.0).map_err(refused)? else { return Err(refused(Ole32Case::WmiNotObject)) };
        if timeout.0 != FOREVER || many.0 != 1 {
            return Err(refused(Ole32Case::WmiNextForm));
        }
        if passed {
            put(&mut state.guest, returned, &0u32.to_le_bytes())?;
            return Ok(Step::Done(Answer::new(WBEM_S_FALSE)));
        }
        Ok(Step::Ask(WmiAsk::Make(Thing::Row(class)), Passing { this: this.0, class, out: out.get(), returned: returned.get() }))
    }

    fn resume(mut state: Self::State<'_>, next: Passing, made: Option<u32>) -> Result<Step<WmiAsk, Passing>, Halt> {
        let made = made.ok_or(refused(Ole32Case::HeapExhausted))?;
        state.wmi.insert(made, Thing::Row(next.class));
        put(&mut state.guest, Va::new(next.out), &made.to_le_bytes())?;
        put(&mut state.guest, Va::new(next.returned), &1u32.to_le_bytes())?;
        let answer = if state.wmi.pass(next.this, next.class) { Answer::fail(WinError::SXS_KEY_NOT_FOUND, S_OK) } else { Answer::new(S_OK) };
        Ok(Step::Done(answer))
    }
}

/// `CoSetProxyBlanket(代理, 認証, 認可, 主体, 認証の水準, なりすましの水準, 身元, 能力)`。
///
/// # 契約
/// - 拒む: WMI の接続でない代理、測った引数 (RPC_C_AUTHN_WINNT・0・NULL・3・3・NULL・0) の他は `Unsupported`
/// - 後: S_OK で、最後のエラーは何度目でも ERROR_NO_TOKEN @test(sake::guests wmi::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn co_set_proxy_blanket(state: Instruments<'_>, (proxy, service, authorization, principal, level, impersonation, identity, capabilities): (ComObject, Number, Number, Va, Number, Number, Va, Flags)) -> Result<Answer, Halt> {
    let settings = [service.0, authorization.0, principal.get(), level.0, impersonation.0, identity.get(), capabilities.0];
    if settings != [AUTHENTICATION_NTLM, 0, 0, LEVEL, LEVEL, 0, 0] || state.wmi.thing(proxy.0) != Ok(Thing::Services) {
        return Err(refused(Ole32Case::OtherBlanket));
    }
    Ok(Answer::fail(WinError::NO_TOKEN, S_OK))
}
