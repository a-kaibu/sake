//! `NSNotificationCenter` の登録と配り先。動きは macOS の記録 (kikizake `mac/objc/golden/appkit-notify.stdout`):
//! 登録した順に配り、同じ登録を二度すると二度届き、観察者を外すとその登録は全て無くなる。

/// 一つの登録。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registration {
    /// 受けるオブジェクト。
    pub observer: u64,
    /// 送るセレクタ。
    pub selector: u64,
    /// 知らせの名前。
    pub name: Vec<u16>,
    /// この相手の知らせだけを受ける。0 はどれでも。
    pub object: u64,
}

/// 名前と相手の決まった、配る一つの知らせ。
#[derive(Clone, Copy, Debug)]
pub struct Posting<'a> {
    /// 名前。
    pub name: &'a [u16],
    /// 相手 (無ければ 0)。
    pub object: u64,
}

/// この画面では起こらないので、登録しても届かないことが正しい、システムの知らせの名前。
const NEVER_POSTED: [&str; 6] = [
    "NSWindowDidEnterFullScreenNotification",
    "NSWindowDidExitFullScreenNotification",
    "NSWindowDidMoveNotification",
    "NSWindowDidResizeNotification",
    "NSWindowDidMiniaturizeNotification",
    "NSWindowDidDeminiaturizeNotification",
];

/// `name` の登録を受けられるか。アプリが自分で送る名前 (`NS` で始まらない) と、この画面で起こらない窓の知らせ。
/// ほかのシステムの知らせは、送る所を測っていないので受けない。
#[must_use]
pub fn observable(name: &[u16]) -> bool {
    let system = name.starts_with(&[u16::from(b'N'), u16::from(b'S')]);
    !system || NEVER_POSTED.iter().any(|never| never.encode_utf16().eq(name.iter().copied()))
}

/// 一つの通知センターの登録。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Center {
    registrations: Vec<Registration>,
}

impl Center {
    /// 登録を足す。
    pub fn add(&mut self, registration: Registration) {
        self.registrations.push(registration);
    }

    /// `observer` の登録を全て外す。
    pub fn remove(&mut self, observer: u64) {
        self.registrations.retain(|registration| registration.observer != observer);
    }

    /// `posting` を受ける観察者とセレクタ (登録した順)。
    ///
    /// # 契約
    /// - 後: 名前が同じで、相手の指定が無いか同じ登録だけ @test(sake-mac-core appkit::notifications::tests::delivery_matches_the_model)
    #[must_use]
    pub fn receivers(&self, posting: Posting<'_>) -> Vec<(u64, u64)> {
        let mut receivers = Vec::new();
        for registration in &self.registrations {
            if registration.name == posting.name && (registration.object == 0 || registration.object == posting.object) {
                receivers.push((registration.observer, registration.selector));
            }
        }
        receivers
    }
}

#[cfg(test)]
mod tests;
