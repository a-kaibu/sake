//! CreateIcon のアイコンの、クラスの大きいアイコンとしての使われ方。

use sake_ordered::BTreeMap;

use super::Hcursor;
use crate::cases::User32Case;
use crate::classes::{Class, Small};

/// CreateIcon のアイコン `icon` の、クラスの大きいアイコンとしての使われ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Usage {
    /// 使うクラスが無い。
    Free,
    /// 一つのクラスが使い、小さいアイコンはまだ作っていない。
    Registered,
    /// 一つのクラスが使い、小さいアイコンを作った。
    Shown,
}

/// アイコン `icon` を使うクラス。
///
///
/// # Errors
/// 二つより多いクラスか、小さいアイコンを渡して登録したクラス。
///
/// # 契約
/// - 拒む: 二つより多いクラスか、小さいアイコンを渡して登録したクラスが使う (Windows で測っていない) ならその場合
/// - 後: 今のプロセスのクラスでの使われ方 @test(sake::guests iconclass::the_default_host_matches_windows)
#[flux_rs::spec(fn(&BTreeMap<u16, Class>, Hcursor) -> Result<Usage, User32Case>)]
pub fn icon_usage(classes: &BTreeMap<u16, Class>, icon: Hcursor) -> Result<Usage, User32Case> {
    let mut usage = Usage::Free;
    for class in classes.values() {
        let icons = class.icons;
        if icons.big != icon.0 && icons.small != Small::Given(icon.0) {
            continue;
        }
        usage = match (usage, icons.small) {
            (Usage::Free, Small::Missing) => Usage::Registered,
            (Usage::Free, Small::Made) => Usage::Shown,
            (Usage::Free, Small::Given(_)) | (Usage::Registered | Usage::Shown, _) => return Err(User32Case::DestroyClassIcon),
        };
    }
    Ok(usage)
}
