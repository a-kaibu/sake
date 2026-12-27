//! 地域とファイルの系の上限を聞く関数 (`setlocale`、`pathconf`)。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_files::{Device, Failure, Kind, Path, Refusal};
use sake_guestmem::region::Region;
use sake_mac_core::locale::{Category, Name, Part};
use sake_mac_core::pathconf::{self, Volume};
use sake_process::input::Input;

use super::super::{Service, Stop, errno};
use crate::end::Case;

/// `setlocale` の名前の入れ物の大きさ (六つの名前を `/` で繋いだ長さと終わりの 0 が入る)。
const NAMES: u64 = 64;

/// `pathconf` が失敗で返す `long` の -1。
const FAILED: u64 = u64::MAX;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `setlocale(category, name)`: 名前が NULL なら聞くだけ、空なら環境変数で選ぶ。C の地域でない名前は扱わずに止める。
    pub(super) fn set_locale(&mut self, category: u64, name: u64) -> Result<u64, Stop> {
        let [a, b, c, d, ..] = category.to_le_bytes();
        let Some(category) = Category::from_number(i32::from_le_bytes([a, b, c, d])) else { return self.set_errno(errno(Refusal::Invalid)).map(|()| 0) };
        if name != 0 {
            let name = self.whole(name)?;
            self.relocate(category, &name)?;
        }
        if self.libc.localized == 0 {
            self.libc.localized = self.allocate(NAMES)?;
        }
        let at = self.libc.localized;
        let mut text = self.libc.locale.named(category);
        text.push(0);
        self.store(at, &text)?;
        Ok(at)
    }

    /// `category` の指す分類の地域を `name` にする。空の名前は、分類ごとに環境変数で選ぶ。
    fn relocate(&mut self, category: Category, name: &[u8]) -> Result<(), Stop> {
        for &part in category.parts() {
            let chosen = if name.is_empty() { self.chosen(part)? } else { Name::read(name).ok_or(Stop::Unmeasured(Case::Format))? };
            self.libc.locale.set(part, chosen);
        }
        Ok(())
    }

    /// `part` を選ぶ環境変数のうち、初めに空でない値を持つものの地域。どれも無ければ `C`。
    fn chosen(&mut self, part: Part) -> Result<Name, Stop> {
        for variable in part.variables() {
            let value = self.environment(variable)?;
            if value == 0 {
                continue;
            }
            let value = self.whole(value)?;
            if !value.is_empty() {
                return Name::read(&value).ok_or(Stop::Unmeasured(Case::Format));
            }
        }
        Ok(Name::C)
    }

    /// `pathconf(path, name)`。
    pub(super) fn path_limit(&mut self, path: u64, name: u64) -> Result<u64, Stop> {
        let path = self.whole(path)?;
        let [a, b, c, d, ..] = name.to_le_bytes();
        let stat = match self.files.stat(Path::here(&path), true) {
            Ok(stat) => stat,
            Err(Failure::Refused(refusal)) => return self.set_errno(errno(refusal)).map(|()| FAILED),
            Err(failure) => return Err(failure.into()),
        };
        let volume = match stat.kind {
            Kind::Directory | Kind::File => Volume::Disk,
            Kind::Device(Device::Null) => Volume::Null,
            Kind::Link | Kind::Device(_) | Kind::Fifo | Kind::Socket => return Err(Stop::Unmeasured(Case::Command)),
        };
        match pathconf::value(volume, i32::from_le_bytes([a, b, c, d])) {
            Some(value) => Ok(value.into()),
            None => self.set_errno(errno(Refusal::Invalid)).map(|()| FAILED),
        }
    }
}
