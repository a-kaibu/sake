//! 送り手の積み重ねの性質。

/// 送られたメッセージの送り手の積み重ね: 三回までの積む・答える・降ろすのどの並びでも、降ろせるのは一番内側の送り手だけで、
/// 断れば何も変えず、先に答えられるのは一番内側の送り手へ一度だけ。`InSendMessage` (`active`) は降ろしていない送り手があるときだけ真。
#[kani::proof]
#[kani::unwind(5)]
fn user_replies_nest() {
    let mut replies = super::Replies::<u8>::new();
    let mut model: [(u8, bool); 3] = [(0, false); 3];
    let mut depth = 0usize;
    assert!(!replies.active());
    for _ in 0..3 {
        let sender: u8 = kani::any();
        let top = depth.checked_sub(1);
        match kani::any::<u8>() % 3 {
            0 => {
                replies.begin(sender);
                model[depth] = (sender, false);
                depth += 1;
            }
            1 => {
                let expected = match top {
                    Some(at) if !model[at].1 => Some(model[at].0),
                    _ => None,
                };
                assert!(replies.reply() == expected);
                if let Some(at) = top {
                    model[at].1 = true;
                }
            }
            _ => {
                let expected = match top {
                    Some(at) if model[at].0 == sender => Some(model[at].1),
                    _ => None,
                };
                assert!(replies.end(sender) == expected);
                if expected.is_some() {
                    depth -= 1;
                }
            }
        }
        assert!(replies.senders() == &model[..depth]);
        assert!(replies.active() == (depth > 0));
        assert!(replies.innermost() == depth.checked_sub(1).map(|at| model[at]));
    }
}
