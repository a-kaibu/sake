//! 部品の情報と、工場そのものを作る方法。

use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::portable::WordOut;
use sake_winapi::args::{ComObject, Revision};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::guestly::pointed;
use crate::answering::{Stop, foreign, given, settled};
use crate::cases::WindowscodecsCase;
use crate::listed::Listed;
use crate::object::Object;
use crate::object::calls::NewWicObject;
use crate::refusal::Refusal;
use crate::source::Objects;

#[cfg(test)]
mod tests;

/// 工場の版 (WINCODEC_SDK_VERSION1・WINCODEC_SDK_VERSION2)。
const VERSIONS: [u32; 2] = [0x236, 0x237];

/// GUID が名指す部品。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Component {
    /// 画素の形式。
    Format,
    /// 画素の形式でない、登録された部品。
    Other,
    /// 登録されていない。
    Unregistered,
}

/// 部品の情報を作る方法の借りる状態。
pub struct State<'a> {
    /// WIC の物の表。
    pub objects: &'a mut Objects,
    /// 作った情報の物のポインタ。
    pub infos: &'a mut BTreeMap<[u8; 16], u32>,
    /// 読んだ部品の表。
    pub listed: &'a mut Listed,
    /// GUID の部品。
    pub component: fn([u8; 16]) -> Component,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 情報の物を作った後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Informed {
    /// 部品の GUID。
    guid: [u8; 16],
    /// ポインタの出力先。
    out: WordOut,
}

impl State<'_> {
    /// 情報の物の参照を一つ増やし、ポインタを出力先へ書いて S_OK。
    fn told(&mut self, address: u32, out: WordOut) -> Result<Step<NewWicObject, Informed>, Halt> {
        self.objects.add_ref(address, foreign())?;
        pointed(&mut self.guest, out, address)?;
        Ok(Step::Done(Answer::new(0)))
    }
}

/// IWICImagingFactory::CreateComponentInfo。
pub struct CreateComponentInfo;

impl Operation for CreateComponentInfo {
    type Args = (ComObject, Va, WordOut);
    type State<'a> = State<'a>;
    type Ask = NewWicObject;
    type Next = Informed;

    /// # 契約
    /// - 拒む: 工場でない物は `NotWicObject` で、画素の形式でない登録された部品は `UnmeasuredComponent` で止まる。GUID を読めないか書けなければ access violation
    /// - 後: GUID か出力先の NULL は E_INVALIDARG、登録されていない GUID は部品の表を全て読んで WINCODEC_ERR_COMPONENTNOTFOUND で出力先は触らない。他は形式ごとに一つの情報を、参照を一つ増やして書く @test(sake::guests wicinfo::the_default_host_matches_windows) @test(sake_windowscodecs_core::factory::components::tests::a_format_has_one_info)
    fn start(mut state: State<'_>, (this, clsid, out): Self::Args) -> Result<Step<NewWicObject, Informed>, Halt> {
        if !matches!(state.objects.kind_ref(this.0), Some(Object::Factory)) {
            return Err(foreign());
        }
        if clsid.get() == 0 || out.at().get() == 0 {
            return Ok(Step::Done(settled(Err(Stop::Refused(Refusal::InvalidArgument)))?));
        }
        let guid = state.guest.read::<16>(clsid)?;
        match (state.component)(guid) {
            Component::Format => {}
            Component::Other => return Err(Halt::Refused(WindowscodecsCase::UnmeasuredComponent.into())),
            Component::Unregistered => {
                let first = state.listed.reach(Listed::Everything);
                let answer = settled(Err(Stop::Refused(Refusal::ComponentNotFound)))?;
                return Ok(Step::Done(if first { Answer::fail(WinError::SUCCESS, answer.value) } else { answer }));
            }
        }
        match state.infos.get(&guid).copied() {
            Some(address) => state.told(address, out),
            None => Ok(Step::Ask(NewWicObject(Object::Info(guid)), Informed { guid, out })),
        }
    }

    fn resume(mut state: State<'_>, Informed { guid, out }: Informed, address: u32) -> Result<Step<NewWicObject, Informed>, Halt> {
        state.infos.insert(guid, address);
        state.told(address, out)
    }
}

/// 工場を作る方法の借りる状態。
pub struct Greeting<'a> {
    /// 工場を作ったことがある。
    pub greeted: &'a mut bool,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 工場を作った後の続き: ポインタの出力先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Founded(WordOut);

/// WICCreateImagingFactory_Proxy。
pub struct CreateImagingFactory;

impl Operation for CreateImagingFactory {
    type Args = (Revision, WordOut);
    type State<'a> = Greeting<'a>;
    type Ask = NewWicObject;
    type Next = Founded;

    /// # 契約
    /// - 拒む: 書けなければ access violation
    /// - 後: 出力先の NULL は E_INVALIDARG、二つの版の番号でなければ WINCODEC_ERR_UNSUPPORTEDVERSION で出力先は触らない。他は参照 1 の新しい工場の IWICImagingFactory を書いて S_OK @test(sake::guests wicflat::the_default_host_matches_windows) @test(sake_windowscodecs_core::factory::components::tests::only_the_two_versions_make_a_factory)
    fn start(state: Greeting<'_>, (version, out): Self::Args) -> Result<Step<NewWicObject, Founded>, Halt> {
        let checked = given(out.at().get()).and_then(|()| if VERSIONS.contains(&version.0) { Ok(()) } else { Err(Refusal::UnsupportedVersion) });
        if let Err(refusal) = checked {
            return Ok(Step::Done(settled(Err(Stop::Refused(refusal)))?));
        }
        *state.greeted = true;
        Ok(Step::Ask(NewWicObject(Object::Factory), Founded(out)))
    }

    fn resume(mut state: Greeting<'_>, Founded(out): Founded, address: u32) -> Result<Step<NewWicObject, Founded>, Halt> {
        pointed(&mut state.guest, out, address)?;
        Ok(Step::Done(Answer::new(0)))
    }
}
