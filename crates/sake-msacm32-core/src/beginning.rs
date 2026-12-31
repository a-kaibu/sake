//! acmStreamOpen。Windows に入っている駆動部で開くか、足した駆動部を試す手順を頼む。非同期に変換する駆動部は無い。決まりは
//! Windows 実機 (guest/acmstream.golden・guest/acmadmin.golden・guest/acmedge.golden・guest/acmuser.golden) で測った。

use sake_num::host_len;
use sake_ordered::BTreeMap;
use sake_winapi::args::{AcmHandle, Flags};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{HandleOut, LongPtr};
use sake_winapi::step::{Answer, Halt, Step};

use crate::adpcm::{Care, Strides};
use crate::answers::{INVALFLAG, INVALHANDLE, INVALPARAM, NOERROR, NOTPOSSIBLE};
use crate::builtin::{AcmDriver, Place, SUPPORT_CODEC, searched};
use crate::cases::Msacm32Case;
use crate::driven::{Call, Drive, Driven, Turn, View, answered, put};
use crate::drivers::{self, Beginning, OpenArgs, SUPPORT_CONVERTER};
use crate::format::{Conversion, Format, TAG_PCM, converted};
use crate::host::{Formats, Listener};
use crate::reading::{format, shape, short, taken};
use crate::state::handles::{Handles, Want};
use crate::state::{Candidate, Stream};

#[cfg(test)]
mod tests;

/// fdwOpen の ACM_STREAMOPENF_QUERY・ASYNC・NONREALTIME と、知らせの受け手の種類。
const OPEN_QUERY: u32 = 1;
const OPEN_ASYNC: u32 = 2;
const OPEN_NONREALTIME: u32 = 4;
const CALLBACKS: u32 = 0x0007_0000;
/// WAVEFILTER のバイト数。
const FILTER: u32 = 32;

/// 変換 `conversion` をする駆動部。`asked` があればその駆動部だけを見る。
fn converter(conversion: &Conversion, from: &Format, to: &Format, asked: Option<Place>) -> Option<Place> {
    let fits = |driver: &AcmDriver| driver.is_codec() == conversion.by_codec() && driver.handles(from.tag()) && driver.handles(to.tag());
    searched().into_iter().find(|(place, driver)| asked.is_none_or(|asked| asked == *place) && fits(driver)).map(|(place, _)| place)
}

/// 旗 `flags` の流れの開き方。
const fn care(flags: u32) -> Care {
    if flags & OPEN_NONREALTIME == 0 { Care::Quick } else { Care::Best }
}

/// Windows に入っている駆動部が、駆動部を決めない `args` の変換をするか。扱わない圧縮の形式なら、開くときに断るように真。
fn convertible(guest: &mut Guest<'_>, args: OpenArgs) -> Result<bool, Halt> {
    let (from, to) = (Va::new(args.from), Va::new(args.to));
    let tags = [short(guest, from)?, short(guest, to)?];
    if !tags.iter().all(|tag| Place::handled(*tag)) {
        return Ok(false);
    }
    if tags.iter().any(|tag| !converted(*tag)) {
        return Ok(true);
    }
    let Some((from, to)) = format(guest, from)?.zip(format(guest, to)?) else { return Ok(false) };
    Ok(Conversion::new(&from, &to, care(args.flags)).is_some_and(|conversion| converter(&conversion, &from, &to, None).is_some()))
}

/// Windows に入っている駆動部で流れを開く。引数の検めは済んでいる。
///
/// # 契約
/// - 後: フィルターは、小さい cbStruct なら MMSYSERR_INVALPARAM、他は ACMERR_NOTPOSSIBLE (元と先が同じ形式のときは最後のエラーを 0 にする)。他は変換する駆動部が無いか非同期なら ACMERR_NOTPOSSIBLE、問いなら流れを作らずに、他は新しい流れを書いて MMSYSERR_NOERROR。最後のエラーは、決めた駆動部が PCM の変換か、決めた圧縮に PCM どうしを求めたのでなければ 0。扱わない形式、読めない形式とフィルター、尽きた HACMSTREAM は扱わない @test(prop_the_stream_open_answers_for_any_arguments) @test(sake::guests acmstream::the_default_host_matches_windows) @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
///
/// # Errors
///
/// 答えずに止まる訳。
pub fn built_in(mut view: View<'_>, args: OpenArgs) -> Result<Answer, Halt> {
    let OpenArgs { out, driver, from, to, filter, flags, .. } = args;
    let (from, to) = (Va::new(from), Va::new(to));
    let asked = view.handles.open.get(&driver).copied();
    // 片方の種類を扱う駆動部が無ければ、もう片方が測っていない圧縮でも開けない。
    let handled = Place::handled(short(&mut view.guest, from)?) && Place::handled(short(&mut view.guest, to)?);
    let formats = if handled { format(&mut view.guest, from)?.zip(format(&mut view.guest, to)?) } else { None };
    let first = !std::mem::replace(&mut view.handles.loaded, true);
    if filter != 0 {
        let [size] = refuse_fault_words(&mut view.guest, filter)?;
        if size < FILTER {
            return Ok(answered(first, INVALPARAM));
        }
        let same = formats.is_some_and(|(from, to)| from == to);
        return Ok(answered(first || same, NOTPOSSIBLE));
    }
    let conversion = formats.and_then(|(from, to)| Conversion::new(&from, &to, care(flags)));
    let keeps = asked.and_then(Place::driver).is_some_and(|driver| !driver.is_codec() || conversion.is_some_and(|conversion| !conversion.by_codec()));
    let clears = first || !keeps;
    let found = formats.zip(conversion).and_then(|((from, to), conversion)| converter(&conversion, &from, &to, asked).map(|place| (place, conversion)));
    let Some((place, conversion)) = found else { return Ok(answered(clears, NOTPOSSIBLE)) };
    if flags & OPEN_ASYNC != 0 {
        return Ok(answered(clears, NOTPOSSIBLE));
    }
    if flags & OPEN_QUERY != 0 {
        return Ok(answered(clears, NOERROR));
    }
    let handle = view.handles.issue_stream().ok_or(Halt::Refused(Msacm32Case::StreamsRunOut.into()))?;
    put(&mut view.guest, out.at(), &out.encoded(handle))?;
    view.handles.streams.insert(handle, Stream { place, conversion, care: care(flags), strides: Strides::default(), prepared: BTreeMap::new() });
    Ok(answered(clears, NOERROR))
}

/// 番地 `at` の一語。
fn refuse_fault_words(guest: &mut Guest<'_>, at: u32) -> Result<[u32; 1], Halt> {
    sake_winapi::step::refuse_fault(guest.words::<1>(Va::new(at)), Msacm32Case::UnreadableArgs)
}

/// acmStreamOpen。
///
/// # 契約
/// - 後: 出力先は始めに NULL。知らない旗は MMSYSERR_INVALFLAG、NULL の形式と問いでない NULL の出力先と受け取らない知らせの受け手は MMSYSERR_INVALPARAM、開いていない HACMDRIVER は MMSYSERR_INVALHANDLE。足した駆動部が関われば試す手順を頼み、他は [`built_in`] の答え @test(prop_the_stream_open_answers_for_any_arguments) @test(sake::guests acmstream::the_default_host_matches_windows) @test(sake::guests acmuser::the_default_host_matches_windows) @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
pub type Open = Driven<OpenCall>;

/// [`Open`] の中身。
pub enum OpenCall {}

impl Call for OpenCall {
    type State<'a> = View<'a>;
    type Args = (HandleOut, AcmHandle, Va, Va, Va, LongPtr, LongPtr, Flags);

    fn start(mut view: View<'_>, (out, driver, from, to, filter, callback, instance, flags): Self::Args) -> Result<Turn, Halt> {
        if out.at().get() != 0 {
            put(&mut view.guest, out.at(), &out.encoded(0))?;
        }
        if flags.0 & !(OPEN_QUERY | OPEN_ASYNC | OPEN_NONREALTIME | CALLBACKS) != 0 {
            return Ok(Step::Done(Answer::new(INVALFLAG)));
        }
        let listens = (Listener { callback: callback.0, instance: instance.0, flags: flags.0 }).listens();
        if from.get() == 0 || to.get() == 0 || (out.at().get() == 0 && flags.0 & OPEN_QUERY == 0) || !listens {
            return Ok(Step::Done(Answer::new(INVALPARAM)));
        }
        if driver.0 != 0 && !view.handles.open.contains_key(&driver.0) && !view.handles.opened_own.contains_key(&driver.0) {
            return Ok(Step::Done(Answer::new(INVALHANDLE)));
        }
        let args = OpenArgs { out, driver: driver.0, from: from.get(), to: to.get(), filter: filter.get(), callback: callback.0, instance: instance.0, flags: flags.0 };
        match own(&mut view.guest, view.handles, args)? {
            Some(turn) => Ok(turn),
            None => Ok(Step::Done(built_in(view, args)?)),
        }
    }
}

/// 足した駆動部が関わるときの一手。関わらなければ `None`。
///
/// 開いた駆動部を決めた非同期の流れと、その駆動部のしない仕事 (同じ種類どうしの変換器か、違う種類の圧縮器) は ACMERR_NOTPOSSIBLE。
fn own(guest: &mut Guest<'_>, handles: &mut Handles, args: OpenArgs) -> Result<Option<Turn>, Halt> {
    let opened = handles.opened_own.get(&args.driver).copied();
    if opened.is_none() && (args.driver != 0 || args.filter != 0 || args.flags & OPEN_ASYNC != 0 || handles.added.is_empty()) {
        return Ok(None);
    }
    let impossible = Some(Step::Done(Answer::new(NOTPOSSIBLE)));
    if args.filter != 0 {
        return Err(Halt::Refused(Msacm32Case::OwnFilter.into()));
    }
    if args.flags & OPEN_ASYNC != 0 {
        return Ok(impossible);
    }
    let (source, given) = shape(guest, Va::new(args.from))?;
    let (target, room) = shape(guest, Va::new(args.to))?;
    // 同じ種類どうしは変換器、違えば圧縮器の仕事で、駆動部は PCM でない側の種類で探す。
    let kind = if source == target { SUPPORT_CONVERTER } else { SUPPORT_CODEC };
    let tag = if source == u32::from(TAG_PCM) { target } else { source };
    let (mut candidates, after) = (handles.openers(false, Want { tag, kind }), handles.openers(true, Want { tag, kind }));
    if let Some(open) = opened
        && handles.added.get(&open.serial).is_none_or(|added| added.support & kind == 0)
    {
        return Ok(impossible);
    }
    let mut quiet = false;
    if opened.is_none() {
        if candidates.is_empty() && after.is_empty() {
            return Ok(None);
        }
        quiet = !std::mem::replace(&mut handles.loaded, true);
        if convertible(guest, args)? {
            candidates.push(Candidate::BuiltIn);
        }
        candidates.extend(after);
    }
    let handle = handles.issue_stream().ok_or(Halt::Refused(Msacm32Case::StreamsRunOut.into()))?;
    // PCM の形式の後ろの cbSize は 0。
    let placed = Formats { given, room };
    let second = placed.second();
    let mut formats = taken(guest, Va::new(args.from), given)?;
    formats.resize(host_len(second), 0);
    formats.extend(taken(guest, Va::new(args.to), room)?);
    let size = placed.size();
    formats.resize(host_len(size), 0);
    let opened = opened.map(|open| (open.serial, open.whom));
    // 足せるのは 32 ビットのプログラムだけなので、駆動部へ渡す値は 32 ビットに収まる。
    let narrow = |value: u64| u32::try_from(value).map_err(|_| Halt::Broken(sake_core::end::Broken::State("x64 の足した駆動部の流れ")));
    let asked = Beginning { tag, kind, formats, second, size, callback: narrow(args.callback)?, instance: narrow(args.instance)?, flags: args.flags, handle, opened, candidates };
    Ok(Some(Step::Ask(Drive(drivers::Operation::Begin { asked, args, quiet }), ())))
}
