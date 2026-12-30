//! システムの書体の集まりを返す方法と、その集まりを持つ CreateTextFormat。集まりとオブジェクトは [`Gather`] で殻に頼む。

#[cfg(test)]
mod tests;

use sake_save::Save;
use sake_winapi::args::{Bool32, ComObject, EnumNumber, SingleBits};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::DwriteCase;
use crate::collections::{Model, Table as Collections, model_of};
use crate::format::Design;
use crate::locales::tagged;
use crate::strings::STRING_LIMIT;
use crate::tags::lower;

/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// システムの書体の集まりの求め方: 同じ工場で同じ求め方の集まりは、生きている間は一つを分け合う (guest/dwcollect.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Asked {
    /// 取り寄せられる書体も含めるか。含めても、機械に取り寄せる書体は無いので中身は変わらない。
    pub remote: bool,
    /// 家族の分け方。
    pub model: Model,
}

impl Asked {
    /// 求め方を選ばない集まり: GetSystemFontCollection と、集まりを渡さない CreateTextFormat。
    pub const USUAL: Asked = Asked { remote: false, model: Model::Shapes };
}

/// 更新を確かめる呼び出しを二度目から受ける機械の違い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recheck {
    /// CI の Windows Server: 最後のエラーを変えない。
    Silent,
    /// 808 の Windows 11: 登録された置き場所の一つが無く、ERROR_PATH_NOT_FOUND。
    MissingPath,
}

/// 工場が配ったシステムの書体の集まり。
#[derive(Debug, Default, Save)]
pub struct Gathered {
    /// 更新を確かめる呼び出しを受けたか (guest/dwfirstchecked.golden)。受けた後の集まりは並びが新しい (guest/dwfresh.golden)。
    checked: bool,
    /// 分け合う、生きている集まり: 求め方とポインタ。一つごとに工場の参照を一つ持つ (guest/dwcollect.golden)。
    collections: Vec<(Asked, u32)>,
}

impl Gathered {
    /// 更新を確かめたか。
    #[must_use]
    pub const fn renewed(&self) -> bool {
        self.checked
    }

    /// 更新を確かめる呼び出し一つ。残す最後のエラーを返す (変えなければ `None`)。
    ///
    /// # 契約
    /// - 後: 初めてなら配った集まりを分け合うのをやめて 0。二度目からは、CI の Windows Server は変えず、808 の Windows 11 は 3 @test(tests::the_first_check_forgets_the_shared_collections) @test(sake::guests dwfirstchecked::the_default_host_matches_windows) @test(sake::guests japan::dwcollect::the_japanese_host_matches_windows)
    pub fn check(&mut self, recheck: Recheck) -> Option<WinError> {
        if !core::mem::replace(&mut self.checked, true) {
            self.collections.clear();
            return Some(WinError::SUCCESS);
        }
        match recheck {
            Recheck::Silent => None,
            Recheck::MissingPath => Some(WinError::PATH_NOT_FOUND),
        }
    }

    /// 求め方 `asked` の、生きている集まり。
    ///
    /// # 契約
    /// - 後: 覚えた同じ求め方の集まりのポインタ @test(tests::the_first_check_forgets_the_shared_collections) @test(sake::guests dwcollect::the_default_host_matches_windows)
    #[must_use]
    pub fn known(&self, asked: Asked) -> Option<u32> {
        self.collections.iter().find(|(known, _)| *known == asked).map(|(_, collection)| *collection)
    }

    /// 作った集まりを覚える。
    pub fn keep(&mut self, asked: Asked, collection: u32) {
        self.collections.push((asked, collection));
    }

    /// 放された集まりを忘れる。
    ///
    /// # 契約
    /// - 後: ポインタが同じ集まりは覚えていない @test(tests::the_first_check_forgets_the_shared_collections) @test(sake::guests dwhold::the_default_host_matches_windows)
    pub fn forget(&mut self, collection: u32) {
        self.collections.retain(|(_, known)| *known != collection);
    }
}

/// 工場の表。書体の集まりかどうかは [`Collections`] で確かめる。
pub trait Table: Collections {
    /// 工場 `this` が配った集まり。工場でなければ `None`。
    fn gathered(&mut self, this: ComObject) -> Option<&mut Gathered>;
}

/// 方法が借りるもの。
pub struct System<'a> {
    /// オブジェクトの表。
    pub table: &'a mut dyn Table,
    /// 更新を確かめる呼び出しの違い。
    pub recheck: Recheck,
    /// 呼び出し元のメモリ。
    pub guest: Guest<'a>,
}

/// 殻への頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gather {
    /// 集まりを作る仕事の準備をして、最後のエラーを (あれば) 変え、集まりに参照を一つ足して返す。
    Collection {
        /// 工場。
        factory: ComObject,
        /// 求め方。
        asked: Asked,
        /// 残す最後のエラー。
        error: Option<WinError>,
    },
    /// 形式を作る仕事の準備をして、集まりに参照を一つ足し、新しい形式を作る。
    Format {
        /// 工場。
        factory: ComObject,
        /// 渡された集まり。無ければ工場のいつもの集まり。
        collection: Option<ComObject>,
        /// 家族の名前。
        family: Vec<u16>,
        /// 地域の名前 (英字は小文字)。
        locale: Vec<u16>,
        /// 書体の選び方と大きさ。
        design: Design,
    },
    /// 形式を作る仕事の準備だけをする (地域の名前を受けないとき)。
    Prepared,
}

impl Ask for Gather {
    /// 作ったか分け合うオブジェクトのポインタ (準備だけの頼みは 0)。
    type Reply = u32;
}

/// 頼みが済んだ後。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Handed {
    /// ポインタを `out` へ書いて S_OK。
    Written(WordOut),
    /// 受けない引数だった。
    Refused,
}

/// `this` が工場であることを確かめ、出力先を NULL にする。
fn begun<'a>(system: &'a mut System<'_>, this: ComObject, out: WordOut) -> Result<&'a mut Gathered, Halt> {
    let gathered = system.table.gathered(this).ok_or(Halt::Refused(DwriteCase::NotObject.into()))?;
    system.guest.write(out.at(), &out.encoded(0))?;
    Ok(gathered)
}

/// 集まりを一つ頼む。`check` が 0 でなければ更新を確かめる。
///
/// # 契約
/// - 後: まず出力先を NULL にし、求め方 `asked` の集まりを頼む @test(tests::a_collection_is_asked_of_a_factory_only) @test(sake::guests dwcollect::the_default_host_matches_windows) @test(sake::guests dwfirstlist::the_default_host_matches_windows)
fn collection(mut system: System<'_>, (this, asked, check, out): (ComObject, Asked, Bool32, WordOut)) -> Result<Step<Gather, Handed>, Halt> {
    let recheck = system.recheck;
    let gathered = begun(&mut system, this, out)?;
    let error = if check.0 == 0 { None } else { gathered.check(recheck) };
    Ok(Step::Ask(Gather::Collection { factory: this, asked, error }, Handed::Written(out)))
}

/// IDWriteFactory::CreateTextFormat の引数。
type FormatArgs = (ComObject, Va, ComObject, EnumNumber, EnumNumber, EnumNumber, SingleBits, Va, WordOut);

/// # 契約
/// - 後: 受ける引数なら、英字を小文字にした地域の名前の形式を頼む。受けない地域の名前は準備だけを頼んで E_INVALIDARG @test(tests::a_format_takes_a_tagged_locale) @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwlocale::the_default_host_matches_windows) @test(sake::guests dwfirstloc::the_default_host_matches_windows)
fn text_format(mut system: System<'_>, (this, family, collection, weight, style, stretch, size, locale, out): FormatArgs) -> Result<Step<Gather, Handed>, Halt> {
    begun(&mut system, this, out)?;
    let design = Design { weight: weight.0, style: style.0, stretch: stretch.0, size: size.0 };
    if family.get() == 0 || locale.get() == 0 || !design.accepted() {
        return Ok(Step::Done(Answer::new(E_INVALIDARG)));
    }
    let collection = (collection.0 != 0).then_some(collection);
    if collection.is_some_and(|collection| system.table.collection(collection).is_none()) {
        return Err(Halt::Refused(DwriteCase::GuestCollection.into()));
    }
    let long = || Halt::Refused(DwriteCase::LongString.into());
    let family = system.guest.wide_string(family, STRING_LIMIT)?.ok_or_else(long)?;
    let mut locale = system.guest.wide_string(locale, STRING_LIMIT)?.ok_or_else(long)?;
    if !tagged(&locale) {
        return Ok(Step::Ask(Gather::Prepared, Handed::Refused));
    }
    for unit in &mut locale {
        *unit = lower(*unit);
    }
    Ok(Step::Ask(Gather::Format { factory: this, collection, family, locale, design }, Handed::Written(out)))
}

/// 頼みが済んだ後の続き。
fn resumed(mut system: System<'_>, handed: Handed, address: u32) -> Result<Step<Gather, Handed>, Halt> {
    Ok(Step::Done(match handed {
        Handed::Written(out) => {
            system.guest.write(out.at(), &out.encoded(address))?;
            Answer::new(S_OK)
        }
        Handed::Refused => Answer::new(E_INVALIDARG),
    }))
}

/// `Operation` の形の方法を一つ。
macro_rules! operation {
    ($(#[$doc:meta])* $name:ident($($arg:ident: $kind:ty),*) = |$system:ident| $start:expr) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = ($($kind,)*);
            type State<'a> = System<'a>;
            type Ask = Gather;
            type Next = Handed;

            fn start($system: System<'_>, ($($arg,)*): Self::Args) -> Result<Step<Gather, Handed>, Halt> {
                $start
            }

            fn resume(system: System<'_>, handed: Handed, address: u32) -> Result<Step<Gather, Handed>, Halt> {
                resumed(system, handed, address)
            }
        }
    };
}

operation! {
    /// IDWriteFactory::GetSystemFontCollection。
    ///
    /// 後: 太さ・幅・傾きの分け方の集まりを書いて S_OK。
    GetSystemFontCollection(this: ComObject, out: WordOut, check: Bool32) = |system| collection(system, (this, Asked::USUAL, check, out))
}

operation! {
    /// IDWriteFactory3::GetSystemFontCollection。
    ///
    /// 後: 太さ・幅・傾きの分け方の集まりを書いて S_OK。
    GetSystemFontCollection3(this: ComObject, remote: Bool32, out: WordOut, check: Bool32) =
        |system| collection(system, (this, Asked { remote: remote.0 != 0, model: Model::Shapes }, check, out))
}

operation! {
    /// IDWriteFactory6 と IDWriteFactory7 の GetSystemFontCollection。
    ///
    /// 後: 頼まれた分け方の集まりを書いて S_OK。更新は確かめない。
    GetSystemFontCollectionByModel(this: ComObject, remote: Bool32, model: EnumNumber, out: WordOut) =
        |system| collection(system, (this, Asked { remote: remote.0 != 0, model: model_of(model.0) }, Bool32(0), out))
}

/// IDWriteFactory::CreateTextFormat。
///
/// 後: まず出力先を NULL にする。NULL のファミリーか地域、受けない太さ・傾き・幅・大きさ ([`Design::accepted`])、受けない地域の名前
/// ([`tagged`]) は E_INVALIDARG。成功なら地域の名前の英字を小文字にした新しい形式で、渡された集まりか、無ければ工場のいつもの集まり
/// ([`Asked::USUAL`]) の参照を一つ持つ。
pub struct CreateTextFormat;

impl Operation for CreateTextFormat {
    type Args = FormatArgs;
    type State<'a> = System<'a>;
    type Ask = Gather;
    type Next = Handed;

    fn start(system: System<'_>, args: FormatArgs) -> Result<Step<Gather, Handed>, Halt> {
        text_format(system, args)
    }

    fn resume(system: System<'_>, handed: Handed, address: u32) -> Result<Step<Gather, Handed>, Halt> {
        resumed(system, handed, address)
    }
}
