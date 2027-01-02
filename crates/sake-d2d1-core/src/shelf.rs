//! 分け合うビットマップの画素を置く棚。CreateSharedBitmap の元と作った物は同じ画素を指し、最後の一つが消えるまで残る。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_vector::image::Image;

/// ビットマップの画素の在り処。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Stored {
    /// そのビットマップだけが持つ。
    Own(Image),
    /// 棚の番号の場所を分け合う。
    Shelved(u32),
}

impl Stored {
    /// 分け合っていない画素を読む。棚の画素は `None`。
    ///
    /// # 契約
    /// - 後: 自分だけの画素だけを返す @test(sake_d2d1_core::shelf::tests::pixels_live_while_anyone_uses_them)
    #[must_use]
    pub const fn own(&self) -> Option<&Image> {
        match self {
            Stored::Own(image) => Some(image),
            Stored::Shelved(_) => None,
        }
    }
}

/// 分け合う画素と、指している物の数。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Kept {
    users: u32,
    image: Image,
}

/// 分け合う画素の棚。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Shelf {
    slots: Vec<Option<Kept>>,
}

impl Shelf {
    /// 番号 `slot` の場所。
    fn kept(&self, slot: u32) -> Option<&Kept> {
        self.slots.get(usize::try_from(slot).ok()?)?.as_ref()
    }

    /// 画素を読む。
    ///
    /// # 契約
    /// - 後: 指している物がある番号の画素、他は `None` @test(sake_d2d1_core::shelf::tests::pixels_live_while_anyone_uses_them)
    #[must_use]
    pub fn image<'a>(&'a self, stored: &'a Stored) -> Option<&'a Image> {
        match stored {
            Stored::Own(image) => Some(image),
            Stored::Shelved(slot) => self.kept(*slot).map(|kept| &kept.image),
        }
    }

    /// 画素を変えるために借りる。
    ///
    /// # 契約
    /// - 後: [`Shelf::image`] と同じ画素 @test(sake_d2d1_core::shelf::tests::pixels_live_while_anyone_uses_them)
    pub fn image_mut<'a>(&'a mut self, stored: &'a mut Stored) -> Option<&'a mut Image> {
        match stored {
            Stored::Own(image) => Some(image),
            Stored::Shelved(slot) => self.slots.get_mut(usize::try_from(*slot).ok()?)?.as_mut().map(|kept| &mut kept.image),
        }
    }

    /// `source` の画素を分け合う、もう一つの在り処。`source` だけの画素は棚に移す。棚に無い番号なら `None`。
    ///
    /// # 契約
    /// - 後: 二つは同じ画素を指し、指している物が一つ増える @test(sake_d2d1_core::shelf::tests::pixels_live_while_anyone_uses_them)
    pub fn share(&mut self, source: &mut Stored) -> Option<Stored> {
        match source {
            Stored::Shelved(slot) => {
                let kept = self.slots.get_mut(usize::try_from(*slot).ok()?)?.as_mut()?;
                kept.users = kept.users.saturating_add(1);
                Some(Stored::Shelved(*slot))
            }
            Stored::Own(image) => {
                let free = self.slots.iter().position(Option::is_none).absent(Absent::NotFound, self.slots.len());
                let slot = u32::try_from(free).ok()?;
                let kept = Some(Kept { users: 2, image: core::mem::replace(image, Image::empty()) });
                match self.slots.get_mut(free) {
                    Some(place) => *place = kept,
                    None => self.slots.push(kept),
                }
                *source = Stored::Shelved(slot);
                Some(Stored::Shelved(slot))
            }
        }
    }

    /// 在り処 `stored` を持つ物が消える。
    ///
    /// # 契約
    /// - 後: 指している物が無くなった画素は捨てる @test(sake_d2d1_core::shelf::tests::pixels_live_while_anyone_uses_them)
    pub fn leave(&mut self, stored: &Stored) {
        let Stored::Shelved(slot) = stored else { return };
        let Ok(at) = usize::try_from(*slot) else { return };
        let Some(place) = self.slots.get_mut(at) else { return };
        let kept = place.take();
        *place = lessened(kept);
    }
}

/// 指している物が一つ減った後の場所。誰も指さなければ空。
fn lessened(kept: Option<Kept>) -> Option<Kept> {
    let Some(Kept { users, image }) = kept else { return None };
    if users <= 1 {
        return None;
    }
    Some(Kept { users: users.saturating_sub(1), image })
}

#[cfg(test)]
mod tests;
