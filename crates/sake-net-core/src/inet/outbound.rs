//! 機械の外の相手との TCP を運ぶ呼ぶ側の口。OS の層はこれを実装し、呼ぶ側 (自分の通信の手段を持つ) はこれだけを使う。

use sake_save::Save;

use super::Endpoint;
use super::attempts::Unreached;

/// 運べなかったわけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stalled {
    /// 今は運べない。
    Later,
    /// ゲストの側はもう受け取らない。
    Gone,
    /// 内部の表が食い違っている。
    Broken(&'static str),
}

/// ゲストが外へ送った伝文。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Letter<S> {
    /// 返事の宛先になるソケット。
    pub sender: S,
    /// 宛先。
    pub to: Endpoint,
    /// 送り手がその宛先に `connect` している (届かない知らせを受けられる)。
    pub connected: bool,
    /// 中身。
    pub data: Vec<u8>,
}

/// 外へのつなぎを引き受ける呼ぶ側の口。
pub trait Outbound {
    /// 返事を待つ接続。返事をすると使えなくなる。
    type Dialer;
    /// 外へ伝文を送ったゲストのソケットの名前。
    type Sender: Copy + Ord;
    /// 外の相手との接続の、呼ぶ側が持つ端。閉じると使えなくなる。
    type Socket;

    /// 外との接続があり、呼ぶ側の働きで進みうるか。
    fn networking(&self) -> bool;
    /// まだ受け取っていない、つないでほしい接続と番地。
    fn dials(&mut self) -> Vec<(Self::Dialer, Endpoint)>;
    /// つながった。`local` は呼ぶ側の送り元。ゲストがもう閉じていれば `None` で、接続は捨てる。
    ///
    /// # Errors
    ///
    /// 内部の表の食い違いは [`Stalled::Broken`]。
    fn dialled(&mut self, dialer: Self::Dialer, local: Endpoint) -> Result<Option<Self::Socket>, Stalled>;
    /// 届かなかった。
    fn unreached(&mut self, dialer: Self::Dialer, why: Unreached);
    /// ゲストが送った内容を読む。ゲストが送りを終えて何も無ければ 0。
    ///
    /// # Errors
    ///
    /// 何も無ければ [`Stalled::Later`]、読み残して閉じられていれば [`Stalled::Gone`]。
    fn receive(&mut self, socket: &Self::Socket, out: &mut [u8]) -> Result<usize, Stalled>;
    /// 外の相手から届いた内容をゲストへ送り、入った長さを返す。
    ///
    /// # Errors
    ///
    /// 一杯なら [`Stalled::Later`]、ゲストが閉じていれば [`Stalled::Gone`]。
    fn send(&mut self, socket: &Self::Socket, data: &[u8]) -> Result<usize, Stalled>;
    /// 外の相手が送りを終えた (FIN)。
    ///
    /// # Errors
    ///
    /// 内部の表の食い違いは [`Stalled::Broken`]。
    fn finish(&mut self, socket: &Self::Socket) -> Result<(), Stalled>;
    /// 接続を閉じる。
    fn close(&mut self, socket: Self::Socket);
    /// 外の相手が切断した (RST)。
    fn reset(&mut self, socket: Self::Socket);
    /// まだ受け取っていない、外へ送ってほしい伝文 (送った順)。
    fn letters(&mut self) -> Vec<Letter<Self::Sender>>;
    /// `sender` 宛てに外から伝文が届いた。
    fn deliver(&mut self, sender: Self::Sender, from: Endpoint, data: &[u8]);
    /// `sender` の伝文が届かなかった。
    fn bounce(&mut self, sender: Self::Sender, why: Unreached);
    /// `sender` のソケットがまだあり、返事を受けうるか。
    fn listening(&self, sender: Self::Sender) -> bool;
}

/// TLS の相手を信じられなかった訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Distrust {
    /// 証明書の発行元を信じられない。
    Issuer,
    /// 証明書の期限の外。
    Date,
    /// 証明書が相手の名前のものでない。
    Name,
    /// 握手ができない。
    Handshake,
    /// 相手の返事が TLS でない。
    Garbled,
    /// 証明書がサーバーの用途のものでない。
    Usage,
}

/// 相手の証明書の検査の組。確かめなくてよい指定と、通らなかった検査の両方を表す。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Checks {
    /// 発行元を信じられること。
    pub issuer: bool,
    /// サーバーの用途であること。
    pub usage: bool,
    /// 期限の中であること。
    pub date: bool,
    /// 相手の名前のものであること。
    pub name: bool,
}

impl Checks {
    /// 通らなかった検査 `failed` のうち、この指定で無視しない初めのものの訳。調べる順は発行元、用途、期限、名前。
    ///
    /// # 契約
    /// - 後: 無視しない検査がすべて通れば `None` @test(the_first_unignored_check_is_reported)
    #[must_use]
    pub fn refusal(self, failed: Checks) -> Option<Distrust> {
        let order = [
            (failed.issuer && !self.issuer, Distrust::Issuer),
            (failed.usage && !self.usage, Distrust::Usage),
            (failed.date && !self.date, Distrust::Date),
            (failed.name && !self.name, Distrust::Name),
        ];
        order.into_iter().find_map(|(refused, why)| refused.then_some(why))
    }
}

/// TLS の相手に求めること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Secure {
    /// 証明書を照らす相手の名前。
    pub name: String,
    /// 確かめない検査。
    pub ignored: Checks,
}

/// TLS で包む接続も引き受ける呼ぶ側の口。TLS は呼ぶ側が話し、ゲストの側は平文を運ぶ。
pub trait SecureOutbound: Outbound {
    /// まだ受け取っていない、TLS でつないでほしい接続と番地と、相手に求めること。
    fn secure_dials(&mut self) -> Vec<(Self::Dialer, Endpoint, Secure)>;
    /// 相手を信じられなかった。
    fn distrusted(&mut self, dialer: Self::Dialer, why: Distrust);
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn checks() -> impl Strategy<Value = Checks> {
        any::<[bool; 4]>().prop_map(|[issuer, usage, date, name]| Checks { issuer, usage, date, name })
    }

    proptest! {
        /// 実機の順 (docs/measured/wininet.md)。無視の指定は自分の検査だけを外す。
        #[test]
        fn the_first_unignored_check_is_reported(ignored in checks(), failed in checks()) {
            let left = [failed.issuer && !ignored.issuer, failed.usage && !ignored.usage, failed.date && !ignored.date, failed.name && !ignored.name];
            let order = [Distrust::Issuer, Distrust::Usage, Distrust::Date, Distrust::Name];
            let first = left.iter().zip(order).find(|(left, _)| **left).map(|(_, why)| why);
            prop_assert_eq!(ignored.refusal(failed), first);
        }
    }
}
