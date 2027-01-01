//! 持ち主の持ち主がある組。

/// 見せる・隠すで `target` と一緒に知らせる組: 持ち主を辿った一番上のウィンドウと、それを辿る全て (持ち主の持ち主があるものも含む)。
/// `order` の順のままで、一番上の持ち主が終わり (Windows 実機 guest/showchain.golden)。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
pub(crate) fn tree<W: Copy + PartialEq>(order: &[W], target: W, owner: &impl Fn(W) -> Option<W>) -> Vec<W> {
    // 持ち主の鎖は並びより長くならない。
    let root = |from: W| {
        let mut at = from;
        for _ in order {
            if let Some(holder) = owner(at) {
                at = holder;
            }
        }
        at
    };
    let eldest = root(target);
    let mut members = Vec::new();
    for other in order {
        if *other != eldest && root(*other) == eldest {
            members.push(*other);
        }
    }
    members.push(eldest);
    members
}
