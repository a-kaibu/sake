//! 駆動部を足す・外す・開く・閉じる・説明を聞く手順。決まりは Windows 実機 (guest/acmuser.golden) で測った。

use sake_msacm32_core::host::{Block, Offset};
use sake_save::Save;
use super::script::{ABOUT, ADDED, CLOSE, DETAILS, DISABLE, ENABLE, FREE, LOAD, NOTIFY, OPEN, Param, SUGGEST, Script, Step, Stop, TAG_DETAILS, Want, Whom, block, with_word, word};
use super::{Added, LOCAL, Tag};
use sake::guest::le_bytes;
use crate::cases::Msacm32Case;
use crate::driver::{INVALPARAM, NODRIVER, NOERROR, NOTPOSSIBLE, SUPPORT_CODEC};

/// ACMDRIVERDETAILSW のバイト数。
pub(super) const DETAILS_SIZE: u32 = 0x708;
/// ACMFORMATTAGDETAILSW のバイト数。
pub(super) const TAG_SIZE: u32 = 0x78;
/// ACMDRVFORMATSUGGEST のバイト数。
const SUGGEST_SIZE: u32 = 0x18;
/// ACMDRVOPENDESCW のバイト数と、fccType ('audc')、dwVersion。
const OPEN_SIZE: u32 = 0x24;
const AUDIO_CODEC: u32 = 0x6364_7561;
const OPEN_VERSION: u32 = 0x0500_0000;
/// pszSectionName の文と、その UTF-16 のバイト数。
const SECTION: &str = "Drivers32\0";
const SECTION_SIZE: u32 = 20;
const _: () = assert!(SECTION.len() == 10);
/// fdwSupport の ACMDRIVERDETAILS_SUPPORTF_CONVERTER。
pub(super) const SUPPORT_CONVERTER: u32 = 2;
/// MMSYSERR_ERROR。
const ERROR: u32 = 1;
/// ACMDM_DRIVER_ABOUT の、画面を出さずに扱うかだけを聞くウィンドウ。
const ASK_ABOUT: u32 = u32::MAX;
/// ACMDRIVERDETAILSW の fdwSupport と cFormatTags の語の番号。
pub(super) const SUPPORT_AT: usize = 6;
const TAGS_AT: usize = 7;

/// 閉じて外す知らせを送る。
///
/// # 契約
/// - 拒む: 答えの要ること
/// - 後: DRV_CLOSE・DRV_DISABLE・DRV_FREE を順に送る @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: script
/// - 失敗: 変えうる script — 途中の答えまで進む
#[flux_rs::spec(fn(&mut Script, Whom) -> Result<(), _>)]
fn farewell(script: &mut Script<'_>, whom: Whom) -> Step<()> {
    for message in [CLOSE, DISABLE, FREE] {
        script.tell(whom, message, 0, 0)?;
    }
    Ok(())
}

/// 駆動部を足す手順。`others` は知らせる他の駆動部で、`global` のときだけ使う。
///
/// # 契約
/// - 拒む: 答えの要ること。圧縮と変換の他の仕事を扱う駆動部は `OwnSupport`。説明した数の形式の種類を答えない駆動部は `RefusedOwnTag` (Windows 実機では呼び手のプロセスが異常終了する)
/// - 後: DRV_LOAD か DRV_OPEN に 0 を答えれば MMSYSERR_NODRIVER、説明を断ればその答え、他は説明と形式の種類を覚えた駆動部。DRV_ENABLE と ACMDM_DRIVER_ABOUT の答えは見ない @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: script
/// - 失敗: 変えうる script — 途中の答えまで進む
#[flux_rs::spec(fn(&mut Script, Whom, bool, &[Whom]) -> Result<Result<Added, u32>, _>)]
pub(super) fn add(script: &mut Script<'_>, whom: Whom, global: bool, others: &[Whom]) -> Step<Result<Added, u32>> {
    if script.tell(whom, LOAD, 0, 0)? == 0 {
        return Ok(Err(NODRIVER));
    }
    script.tell(whom, ENABLE, 0, 0)?;
    let instance = script.tell(whom, OPEN, 0, 0)?;
    if instance == 0 {
        return Ok(Err(NODRIVER));
    }
    let whom = Whom { instance, ..whom };
    let told = script.show(whom, DETAILS, block(&[DETAILS_SIZE], sake::guest::host_len(DETAILS_SIZE)), 0)?;
    if told.value != NOERROR {
        farewell(script, whom)?;
        return Ok(Err(told.value));
    }
    let support = word(&told.block, SUPPORT_AT);
    if support & !(SUPPORT_CODEC | SUPPORT_CONVERTER) != 0 {
        return Err(Stop::Refuse(Msacm32Case::OwnSupport));
    }
    let mut tags = Vec::new();
    let mut asked = block(&[TAG_SIZE], sake::guest::host_len(TAG_SIZE));
    for index in 0..word(&told.block, TAGS_AT) {
        let told = script.show(whom, TAG_DETAILS, with_word(asked, 1, index), 0)?;
        if told.value != NOERROR {
            return Err(Stop::Refuse(Msacm32Case::RefusedOwnTag));
        }
        asked = told.block;
        tags.push(Tag { tag: word(&asked, 2), size: word(&asked, 3) });
    }
    script.tell(whom, ADDED, 0, 0)?;
    script.tell(whom, ABOUT, ASK_ABOUT, 0)?;
    if global {
        announce(script, others)?;
        announce(script, &[whom])?;
    }
    Ok(Ok(Added { whom, global, support: if global { support } else { support | LOCAL }, tags }))
}

/// 駆動部を外す手順。`others` は、外した後に知らせる他の駆動部 (知らせないなら `None`)。
///
/// # 契約
/// - 拒む: 答えの要ること
/// - 後: 閉じて外す知らせを送る。`others` があれば、最後のエラーを 0 にしてから、それぞれに ACMDM_DRIVER_NOTIFY を送る @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: script
/// - 失敗: 変えうる script — 途中の答えまで進む
#[flux_rs::spec(fn(&mut Script, Whom, Option<&[Whom]>) -> Result<(), _>)]
pub(super) fn remove(script: &mut Script<'_>, whom: Whom, others: Option<&[Whom]>) -> Step<()> {
    farewell(script, whom)?;
    let Some(others) = others else { return Ok(()) };
    script.ask(Want::Quiet)?;
    announce(script, others)
}

/// 並びが変わったことを知らせる。
///
/// # 契約
/// - 拒む: 答えの要ること
/// - 後: `everyone` の順に ACMDM_DRIVER_NOTIFY を送る。答えは見ない @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: script
/// - 失敗: 変えうる script — 途中の答えまで進む
#[flux_rs::spec(fn(&mut Script, &[Whom]) -> Result<(), _>)]
pub(super) fn announce(script: &mut Script<'_>, everyone: &[Whom]) -> Step<()> {
    for whom in everyone {
        script.tell(*whom, NOTIFY, 0, 0)?;
    }
    Ok(())
}

/// プロセスの終わりに、残った駆動部を片付ける。
///
/// # 契約
/// - 拒む: 答えの要ること
/// - 後: `everyone` の順に、閉じて外す知らせを送る @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: script
/// - 失敗: 変えうる script — 途中の答えまで進む
#[flux_rs::spec(fn(&mut Script, &[Whom]) -> Result<(), _>)]
pub(super) fn leave(script: &mut Script<'_>, everyone: &[Whom]) -> Step<()> {
    for whom in everyone {
        farewell(script, *whom)?;
    }
    Ok(())
}

/// 駆動部を開く手順。
///
/// # 契約
/// - 拒む: 答えの要ること
/// - 後: ACMDRVOPENDESCW を渡した DRV_OPEN の答えを dwDriverId にした受け手。0 を答えれば MMSYSERR_ERROR @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: script
/// - 失敗: 変えうる script — 途中の答えまで進む
///
/// 篩型で絞らない: 答えはどの値でも (手続きの値を返すだけ)
#[flux_rs::spec(fn(&mut Script, Whom) -> Result<Result<Whom, u32>, _>)]
pub(super) fn open(script: &mut Script<'_>, whom: Whom) -> Step<Result<Whom, u32>> {
    // pszSectionName は "Drivers32"、pszAliasName は足したモジュールの小文字の道筋。
    let mut names = le_bytes(&SECTION.encode_utf16().collect::<Vec<u16>>());
    let alias = script.ask(Want::Alias(whom.owner))?.block;
    names.extend(alias);
    let size = u32::try_from(names.len()).map_err(|_| Stop::Refuse(Msacm32Case::OwnMemory))?;
    let at = script.ask(Want::Place(Block(OPEN_SIZE).grown(Offset(size))))?.value;
    let section_at = at.wrapping_add(OPEN_SIZE);
    script.store(at, &[OPEN_SIZE, AUDIO_CODEC, 0, OPEN_VERSION, 0, 0, section_at, section_at.wrapping_add(SECTION_SIZE), 0])?;
    script.ask(Want::Store { at: section_at, bytes: names })?;
    let instance = script.tell(whom, OPEN, 0, at)?;
    Ok(if instance == 0 { Err(ERROR) } else { Ok(Whom { instance, ..whom }) })
}

/// 勧めを聞く相手と引数。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Suggestion {
    /// 元の形式の番地とバイト数。
    #[save(1)]
    pub(super) from: u32,
    #[save(2)]
    pub(super) given: u32,
    /// 写す先の番地とバイト数。
    #[save(3)]
    pub(super) to: u32,
    #[save(4)]
    pub(super) room: u32,
    /// 駆動部へ渡す fdwSuggest。
    #[save(5)]
    pub(super) flags: u32,
    /// 求めた種類の大きさを聞く駆動部と、その種類。
    #[save(6)]
    pub(super) sizer: Option<(Whom, u32)>,
    /// 初めに聞く駆動部。
    #[save(7)]
    pub(super) before: Vec<Whom>,
    /// Windows に入っている駆動部の答え: 関数の値と、書く位置と中身。聞かなければ `None`。
    #[save(8)]
    pub(super) built_in: Option<(u32, Vec<(u32, Vec<u8>)>)>,
    /// 終わりに聞く駆動部。
    #[save(9)]
    pub(super) after: Vec<Whom>,
    /// 全ての駆動部から探しているか。
    #[save(10)]
    pub(super) searching: bool,
    /// 元が PCM なので、種類を PCM に決めて初めに聞いているか。
    #[save(11)]
    pub(super) implied: bool,
}

/// 形式を勧めてもらう手順。
///
/// # 契約
/// - 拒む: 答えの要ること。PCM に決めた問いを全ての駆動部が断れば `UnmeasuredOwnSuggest`
/// - 後: 求めた種類の大きさを答えない駆動部の答え、写す先がその大きさに足りなければ MMSYSERR_INVALPARAM、他は初めに勧めた駆動部の MMSYSERR_NOERROR か、終わりに断った駆動部の答え。全ての駆動部から探せば最後のエラーは 0 @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: script
/// - 失敗: 変えうる script — 途中の答えまで進む
///
/// 篩型で絞らない: 答えはどの値でも (手続きの値を返すだけ)
#[flux_rs::spec(fn(&mut Script, &Suggestion) -> Result<u32, _>)]
pub(super) fn suggest(script: &mut Script<'_>, asked: &Suggestion) -> Step<u32> {
    let answer = offered(script, asked)?;
    if answer != NOERROR && asked.implied {
        return Err(Stop::Refuse(Msacm32Case::UnmeasuredOwnSuggest));
    }
    if asked.searching {
        script.ask(Want::Quiet)?;
    }
    Ok(answer)
}

/// [`suggest`] の、最後のエラーと扱わない使い方を見る前の答え。
///
/// # 契約
/// - 拒む: 答えの要ること
/// - 後: 大きさを先に聞き、初めの駆動部、Windows の駆動部、終わりの駆動部の順に聞く @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: script
/// - 失敗: 変えうる script — 途中の答えまで進む
///
/// 篩型で絞らない: 答えはどの値でも (手続きの値を返すだけ)
#[flux_rs::spec(fn(&mut Script, &Suggestion) -> Result<u32, _>)]
fn offered(script: &mut Script<'_>, asked: &Suggestion) -> Step<u32> {
    if let Some((whom, tag)) = asked.sizer {
        let told = script.show(whom, TAG_DETAILS, block(&[TAG_SIZE, 0, tag], sake::guest::host_len(TAG_SIZE)), 1)?;
        if told.value != NOERROR {
            return Ok(told.value);
        }
        if asked.room < word(&told.block, 3) {
            return Ok(INVALPARAM);
        }
    }
    let mut answer = NOTPOSSIBLE;
    for whom in &asked.before {
        answer = ask_one(script, *whom, asked)?;
        if answer == NOERROR {
            return Ok(NOERROR);
        }
    }
    if let Some((value, writes)) = &asked.built_in {
        for (at, bytes) in writes {
            script.ask(Want::Store { at: Block(asked.to).field(Offset(*at)), bytes: bytes.clone() })?;
        }
        answer = *value;
        if answer == NOERROR {
            return Ok(NOERROR);
        }
    }
    for whom in &asked.after {
        answer = ask_one(script, *whom, asked)?;
        if answer == NOERROR {
            return Ok(NOERROR);
        }
    }
    Ok(answer)
}

/// 一つの駆動部に勧めを聞く。
///
/// # 契約
/// - 拒む: 答えの要ること
/// - 後: ACMDRVFORMATSUGGEST を渡した ACMDM_FORMAT_SUGGEST の答え。形式は駆動部が写す先へ直に書く @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: script
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 答えはどの値でも (手続きの値を返すだけ)
#[flux_rs::spec(fn(&mut Script, Whom, &Suggestion) -> Result<u32, _>)]
fn ask_one(script: &mut Script<'_>, whom: Whom, asked: &Suggestion) -> Step<u32> {
    let words = [SUGGEST_SIZE, asked.flags, asked.from, asked.given, asked.to, asked.room];
    let told = script.ask(Want::Send { whom, message: SUGGEST, first: Param::Block(le_bytes(&words)), second: Param::Value(0) })?;
    Ok(told.value)
}
