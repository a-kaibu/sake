//! 結び付け: セグメントに配ったセレクターと他のモジュールの番地で、イメージの内容を実行できる形にする。

use crate::fixup::{self, Address, Outside};
use crate::ne::{AutoData, Entries, Entry, Far, Image, Kind, Name, Place, Segment, Target};
use crate::selector::Selector;

/// 他のモジュールの入口の指し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol<'a> {
    /// 序数。
    Ordinal(u16),
    /// 名前。
    Named(&'a Name),
}

/// 結び付けの失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkError<E> {
    /// セレクターの数がセグメントの数に足りない。
    Selectors,
    /// 再配置の指す入口かモジュールが、イメージに無い。
    Missing,
    /// 再配置の場所がセグメントの外にある。
    Site,
    /// 他のモジュールの入口が決まらない。
    Import(E),
}

/// 関数の頭で、AX に自分の DS を入れる 3 バイトの形 (`push ds; pop ax; nop` と `mov ax, ds; nop`)。
const OWN_DATA: [[u8; 3]; 2] = [[0x1E, 0x58, 0x90], [0x8C, 0xD8, 0x90]];
/// 呼ぶ側が AX に入れたデータのセグメントをそのまま使う形 (`nop` が三つ)。
const CALLER_DATA: [u8; 3] = [0x90; 3];

/// セグメントの中の場所 `far` の番地。
///
/// # 契約
/// - 拒む: セグメントのセレクターが無ければ `None`
/// - 後: セグメントの番号のセレクターと、同じ位置 @test(every_kind_of_target_is_written)
///
/// 篩型で絞らない: 並びはどの長さでも (無ければ None で返す)
#[flux_rs::spec(fn(&[Selector], Far) -> Option<Address>)]
fn address(selectors: &[Selector], far: Far) -> Option<Address> {
    let selector = selectors.get(far.segment.index())?;
    Some(Address { selector: selector.get(), offset: far.offset })
}

/// 序数 `ordinal` の入口の番地。定数の入口は、位置が定数でセレクターが 0。
///
/// # 契約
/// - 拒む: 序数に入口が無いか、セグメントのセレクターが無ければ `None`
/// - 後: 入口の指す場所の番地 @test(every_kind_of_target_is_written)
///
/// 篩型で絞らない: 序数はどの値でも (無ければ None で返す)
#[flux_rs::spec(fn(&Entries, &[Selector], u16) -> Option<Address>)]
#[must_use]
pub fn entry(entries: &Entries, selectors: &[Selector], ordinal: u16) -> Option<Address> {
    match entries.get(ordinal)?.place {
        Place::Fixed(far) | Place::Moveable(far) => address(selectors, far),
        Place::Constant(value) => Some(Address { selector: 0, offset: value }),
    }
}

/// 外へ見せる関数 `entry` の頭の 3 バイトの、置き換えた形。`data` は自動データのセレクター。
///
/// アプリの関数は呼ぶ側 (`MakeProcInstance` の作る入口) が AX に入れた実体のデータを使い、DLL の関数は一つだけの自分の
/// データを使う (Microsoft KB Q105137)。
///
/// # 契約
/// - 拒む: 外へ見せないか、自動データを使わない入口なら `None`
/// - 後: 実体ごとの自動データなら `nop` 三つ、分け合う自動データなら `mov ax, data` @test(exported_functions_load_the_right_data)
///
/// 篩型で絞らない: セレクターはどの値でも (書くだけ)
#[flux_rs::spec(fn(Entry, AutoData, &[Selector]) -> Option<[u8; 3]>)]
fn head(entry: Entry, auto_data: AutoData, selectors: &[Selector]) -> Option<[u8; 3]> {
    if !entry.exported {
        return None;
    }
    match auto_data {
        AutoData::Multiple(_) => Some(CALLER_DATA),
        AutoData::Single(segment) if entry.shared_data => {
            let [low, high] = selectors.get(segment.index())?.get().to_le_bytes();
            Some([0xB8, low, high])
        }
        AutoData::Single(_) | AutoData::None => None,
    }
}

/// `at` からの 3 バイトが [`OWN_DATA`] の形なら `made` にする。
///
/// # 契約
/// - 後: 形が合う所だけが `made` になる @test(exported_functions_load_the_right_data)
/// - 変える: contents
///
/// 篩型で絞らない: 位置はどの値でも (外なら変えない)
#[flux_rs::spec(fn(&mut [u8], u16, [u8; 3]))]
fn replace(contents: &mut [u8], at: u16, made: [u8; 3]) {
    let Some(rest) = contents.get_mut(usize::from(at)..) else { return };
    let Some(bytes) = rest.get_mut(..3) else { return };
    if OWN_DATA.iter().any(|own| own == bytes) {
        bytes.copy_from_slice(&made);
    }
}

/// 外へ見せる関数の頭を、[`head`] の形へ書き換える。
///
/// # 契約
/// - 後: コードのセグメントの、頭が [`OWN_DATA`] の形の関数だけが変わる @test(exported_functions_load_the_right_data)
/// - 変える: segments
///
/// 篩型で絞らない: 並びはどの長さでも (無い所は変えない)
#[flux_rs::spec(fn(&mut [Segment], &Entries, AutoData, &[Selector]))]
fn heads(segments: &mut [Segment], entries: &Entries, auto_data: AutoData, selectors: &[Selector]) {
    for entry in entries.iter() {
        let (Place::Fixed(far) | Place::Moveable(far)) = entry.place else { continue };
        let Some(made) = head(entry, auto_data, selectors) else { continue };
        if let Some(segment) = segments.get_mut(far.segment.index())
            && matches!(segment.kind, Kind::Code { .. })
        {
            replace(&mut segment.contents, far.offset, made);
        }
    }
}

/// イメージ `image` の全ての再配置を書き、外へ見せる関数の頭を直す。`selectors` はセグメントの番号の順のセレクター、
/// `import` は他のモジュールの入口の番地を返す。
///
/// 浮動小数点の再配置は、コプロセッサの無い機械で命令を割り込みへ書き換えるための印なので、書かない。
///
/// # 契約
/// - 拒む: セレクターが足りなければ `Selectors`、相手が無ければ `Missing`、場所が外なら `Site`、`import` の失敗は `Import`
/// - 後: 全ての場所に相手の番地があり、外へ見せる関数は自動データの持ち方に合う頭を持つ @test(every_kind_of_target_is_written) @test(exported_functions_load_the_right_data)
/// - 変える: image
/// - 失敗: 変えうる image — 失敗した再配置の前までは書いてある (イメージは使えない) @test(what_cannot_be_linked_is_named)
///
/// 篩型で絞らない: 並びはどの長さでも (足りなければ Err で返す)
#[flux_rs::spec(fn<E, F>(&mut Image, &[Selector], F) -> Result<(), LinkError<E>>)]
pub fn link<E, F: FnMut(&Name, Symbol<'_>) -> Result<Address, E>>(image: &mut Image, selectors: &[Selector], mut import: F) -> Result<(), LinkError<E>> {
    if selectors.len() < image.segments.len() {
        return Err(LinkError::Selectors);
    }
    for segment in &mut image.segments {
        for relocation in &segment.relocations {
            let target = match &relocation.target {
                Target::Internal(far) => address(selectors, *far).ok_or(LinkError::Missing)?,
                Target::Entry(ordinal) => entry(&image.entries, selectors, *ordinal).ok_or(LinkError::Missing)?,
                Target::Ordinal { module, ordinal } => {
                    let module = image.modules.get(*module).ok_or(LinkError::Missing)?;
                    import(module, Symbol::Ordinal(*ordinal)).map_err(LinkError::Import)?
                }
                Target::Named { module, name } => {
                    let module = image.modules.get(*module).ok_or(LinkError::Missing)?;
                    import(module, Symbol::Named(name)).map_err(LinkError::Import)?
                }
                Target::Coprocessor(_) => continue,
            };
            fixup::write(&mut segment.contents, relocation, target).map_err(|Outside| LinkError::Site)?;
        }
    }
    heads(&mut image.segments, &image.entries, image.auto_data, selectors);
    Ok(())
}

#[cfg(test)]
mod tests;
