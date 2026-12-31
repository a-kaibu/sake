//! 解放するオブジェクトの、アプリの状態を捨てる。

use sake_mac_core::objc::objects::Objects;

use super::{App, receiver};
use crate::calls::Stop;

impl App {
    /// 解放するオブジェクト `at` の状態を捨てる。
    ///
    /// # 契約
    /// - 拒む: 窓と、下の部品を持つ部品の解放は `Unsupported` @test(sake-mac::messaging a_view_with_subviews_is_not_deallocated)
    /// - 後: `at` の状態は無い
    pub(in crate::calls) fn forget(&mut self, at: u64, objects: &mut Objects) -> Result<(), Stop> {
        if self.screen.windows.contains_key(&at) || self.screen.views.get(&at).is_some_and(|view| !view.subviews.is_empty()) {
            return Err(receiver());
        }
        self.screen.views.remove(&at);
        self.timers.forget(at);
        self.colors.remove(&at);
        self.alerts.remove(&at);
        self.notifying.forget(at);
        self.screen.tab_items.remove(&at);
        self.screen.menus.menus.remove(&at);
        self.screen.menus.items.remove(&at);
        self.pumping.forget(at);
        self.painting.backgrounds.remove(&at);
        // (持っていた中のオブジェクトを手放す)
        let held = self.arrays.remove(&at);
        if self.filings.forget(at) {
            for object in held.into_iter().flatten() {
                objects.autorelease(object);
            }
        }
        Ok(())
    }
}
