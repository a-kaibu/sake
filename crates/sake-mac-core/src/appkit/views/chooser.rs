//! 共有のフォントのパネル (`NSFontPanel`)。
//!
//! 家族の一覧と、選んだ家族の書体の一覧を持つ。並びと選び方は macOS 26 の記録 (`guest/mac/golden/appkit-fontpanel.stdout`)。
//! 一覧の家族は、sake が持つ家族のうち本物のパネルに出るもの (Courier は本物のパネルに出ない)。

use super::{Opening, Pressed, Screen};
use crate::appkit::fonts::{Face, Family};

/// 一覧の家族 (本物のパネルと同じく名前の順)。
pub const FAMILIES: [Family; 4] = [Family::Arial, Family::Helvetica, Family::Menlo, Family::Times];

/// 書体の一覧の長さの上限。
const MOST_FACES: usize = 6;

const fn face(family: Family, bold: bool, italic: bool) -> Face {
    Face { family, bold, italic }
}

/// 斜体、太字の順の四つの書体。
const fn four(family: Family) -> [Face; 4] {
    [face(family, false, false), face(family, false, true), face(family, true, false), face(family, true, true)]
}

const ARIAL: [Face; 4] = four(Family::Arial);
const MENLO: [Face; 4] = four(Family::Menlo);
const TIMES: [Face; 4] = four(Family::Times);
const HELVETICA: [Face; MOST_FACES] = [
    face(Family::Helvetica, false, false),
    face(Family::Helvetica, false, true),
    face(Family::HelveticaLight, false, false),
    face(Family::HelveticaLight, false, true),
    face(Family::Helvetica, true, false),
    face(Family::Helvetica, true, true),
];

/// 家族 `family` の書体の一覧。一覧に無い家族は空。
#[must_use]
pub const fn faces(family: Family) -> &'static [Face] {
    match family {
        Family::Arial => &ARIAL,
        Family::Menlo => &MENLO,
        Family::Times => &TIMES,
        Family::Helvetica | Family::HelveticaLight => &HELVETICA,
        Family::System | Family::Courier => &[],
    }
}

/// 一覧の中の家族。Helvetica の細い書体は Helvetica。
const fn listed(family: Family) -> Family {
    match family {
        Family::HelveticaLight => Family::Helvetica,
        Family::System | Family::Helvetica | Family::Times | Family::Menlo | Family::Courier | Family::Arial => family,
    }
}

/// 書体の一覧での名前。
#[must_use]
pub const fn style(face: Face) -> &'static str {
    let oblique = matches!(face.family, Family::Helvetica | Family::HelveticaLight);
    match (matches!(face.family, Family::HelveticaLight), face.bold, face.italic) {
        (true, _, false) => "Light",
        (true, _, true) => "Light Oblique",
        (false, false, false) => "Regular",
        (false, true, false) => "Bold",
        (false, false, true) if oblique => "Oblique",
        (false, false, true) => "Italic",
        (false, true, true) if oblique => "Bold Oblique",
        (false, true, true) => "Bold Italic",
    }
}

/// パネルの窓。番地はゲストのオブジェクトの番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chooser {
    /// 窓 (`NSFontPanel`)。
    pub window: u64,
    /// 中身の部品。
    pub content: u64,
    /// 一覧で選んでいる書体。
    pub chosen: Option<Face>,
    /// 画面の木の番号の始まり。家族の一覧、家族の項目、書体の一覧、書体の項目の順に使う。
    pub serials: u32,
}

impl Chooser {
    /// 家族の一覧の番号。
    #[must_use]
    pub const fn family_list(self) -> u32 {
        self.serials
    }

    /// `index` 番目の家族の番号。
    #[must_use]
    pub fn family_item(self, index: usize) -> u32 {
        self.offset(1, index)
    }

    /// 書体の一覧の番号。
    #[must_use]
    pub fn face_list(self) -> u32 {
        self.offset(1, FAMILIES.len())
    }

    /// `index` 番目の書体の番号。
    #[must_use]
    pub fn face_item(self, index: usize) -> u32 {
        self.offset(2, FAMILIES.len().saturating_add(index))
    }

    fn offset(self, base: u32, index: usize) -> u32 {
        // (番号は一覧の長さまでで、`u32` に収まる)
        let index = match u32::try_from(index) {
            Ok(index) => index,
            Err(core::num::TryFromIntError { .. }) => u32::MAX,
        };
        self.serials.saturating_add(base).saturating_add(index)
    }
}

/// パネルの持つ番号の数。
const SERIALS: usize = 2 + FAMILIES.len() + MOST_FACES;

impl Screen {
    /// 出ていないフォントのパネルを作り、`selected` の書体が一覧にあれば選んでおく。
    pub fn open_chooser(&mut self, opening: Opening, selected: Option<Face>) {
        let Opening { window, content, .. } = opening;
        self.open(opening);
        if let Some(found) = self.windows.get_mut(&window) {
            found.title = "Fonts".encode_utf16().collect();
        }
        let serials = self.number();
        for _ in 1..SERIALS {
            self.number();
        }
        self.chooser = Some(Chooser { window, content, chosen: None, serials });
        if let Some(face) = selected {
            self.follow(face);
        }
    }

    /// アプリが `setSelectedFont:` で決めた書体を一覧で選ぶ。一覧に無い家族の書体では、選んでいるものを変えない。
    pub const fn follow(&mut self, face: Face) {
        let Some(chooser) = self.chooser else { return };
        if !faces(face.family).is_empty() {
            self.chooser = Some(Chooser { chosen: Some(face), ..chooser });
        }
    }

    /// 番号 `serial` がパネルの項目なら押す。
    pub(super) fn press_chooser(&mut self, serial: u32) -> Option<Result<Pressed, super::Refused>> {
        let chooser = self.chooser?;
        if !self.windows.get(&chooser.window).is_some_and(|window| window.visible) {
            return None;
        }
        if let Some(index) = (0..FAMILIES.len()).find(|&index| chooser.family_item(index) == serial) {
            let family = *FAMILIES.get(index)?;
            return Some(self.choose_family(chooser, family));
        }
        let listed = chooser.chosen.map(|chosen| faces(chosen.family))?;
        let index = (0..listed.len()).find(|&index| chooser.face_item(index) == serial)?;
        let face = *listed.get(index)?;
        self.chooser = Some(Chooser { chosen: Some(face), ..chooser });
        Some(Ok(Pressed::Chose(face)))
    }

    /// 家族を選ぶ。太字と斜体は選んでいた書体のものを持ち越す (測った形)。
    fn choose_family(&mut self, chooser: Chooser, family: Family) -> Result<Pressed, super::Refused> {
        let face = match chooser.chosen {
            Some(chosen) if listed(chosen.family) == family => chosen,
            // (細い書体から別の家族を選ぶ形は測っていない)
            Some(chosen) if matches!(chosen.family, Family::HelveticaLight) => return Err(super::Refused::Unmeasured),
            Some(chosen) => Face { family, bold: chosen.bold, italic: chosen.italic },
            None => Face { family, bold: false, italic: false },
        };
        self.chooser = Some(Chooser { chosen: Some(face), ..chooser });
        Ok(Pressed::Chose(face))
    }
}

#[cfg(test)]
mod tests;
