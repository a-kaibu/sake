//! 外への接続は、ホストが届けるまで待つ。

use kome::Instant;
use sake_core::host::Clock as _;
use sake_cpu::Flags;
use sake_x64::{Cpu, Reg};

use crate::guest::{DATA, Guest, OUT, SIZE, calling};

#[test]
fn outside_connections_wait_for_the_host() {
    use sake_mac::calls::Outcome;
    use sake_net_core::inet::Endpoint;
    use sake_net_core::inet::outbound::Outbound;
    use sake_net_core::inet::attempts::Unreached;

    const MORE: u64 = DATA + SIZE;
    const LONG: u64 = 6 << 20;
    let mut guest = Guest::new();
    // 10.0.0.1:7
    guest.put(DATA, &[16, 2, 0, 7, 10, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
    // 引き受ける前は、ネットワークに届かない
    assert_eq!(guest.call(97, &[2, 1, 0]), Ok(Ok((3, 0))));
    assert_eq!(guest.call(98, &[3, DATA, 16]), Ok(Err(51)));
    guest.files.wire().open([10, 0, 0, 2]);
    let mut connect = calling(98, &[3, DATA, 16]);
    assert_eq!(guest.once(&mut connect), Ok(Outcome::Wait));
    let dials = guest.files.wire().dials();
    assert_eq!(dials.len(), 1);
    assert_eq!(guest.once(&mut connect), Ok(Outcome::Wait));
    let [(dialer, _)] = <[_; 1]>::try_from(dials).unwrap();
    let socket = guest.files.wire().dialled(dialer, Endpoint { address: [10, 0, 0, 2], port: 50000 }).unwrap().unwrap();
    assert_eq!(guest.once(&mut connect), Ok(Outcome::Continue));
    assert_eq!((connect.reg(Reg::Rax), connect.flags.any(Flags::CF)), (0, false));
    // 外が読むまで、長い送りは戻らない
    assert_eq!(guest.call(197, &[MORE, 8 << 20, 3, 0x1012, u64::MAX, 0]), Ok(Ok((MORE, 0))));
    let data: Vec<u8> = (0..=250).cycle().take(usize::try_from(LONG).unwrap()).collect();
    guest.put(MORE, &data);
    let mut send = calling(133, &[3, MORE, LONG, 0, 0, 0]);
    let (mut arrived, mut waits) = (Vec::new(), 0);
    let mut piece = vec![0; 1 << 16];
    loop {
        let outcome = guest.once(&mut send).unwrap();
        while let Ok(count) = guest.files.wire().receive(&socket, &mut piece) {
            assert_ne!(count, 0);
            arrived.extend_from_slice(&piece[..count]);
        }
        if outcome == Outcome::Continue {
            break;
        }
        waits += 1;
        assert!(waits < 1000);
    }
    assert!(waits > 0);
    assert_eq!((send.reg(Reg::Rax), arrived == data), (LONG, true));
    // 返事が来るまで受け取りは待ち、来れば受け取る
    let woken = |guest: &mut Guest, mut waiting: Cpu, data: &[u8]| {
        assert_eq!(guest.once(&mut waiting), Ok(Outcome::Wait));
        assert_eq!(guest.files.wire().send(&socket, data), Ok(data.len()));
        assert_eq!(guest.once(&mut waiting), Ok(Outcome::Continue));
        waiting.reg(Reg::Rax)
    };
    assert_eq!((woken(&mut guest, calling(29, &[3, OUT, 4, 0, 0, 0]), b"pong"), guest.get(OUT, 4)), (4, b"pong".to_vec()));
    // 外の相手を待つ poll は呼ぶ側に返し、届けば起きたことを、期限が過ぎれば 0 を答える
    guest.put(OUT, &[3, 0, 0, 0, 1, 0, 0, 0]);
    assert_eq!((woken(&mut guest, calling(230, &[OUT, 1, 1000]), b"!"), guest.get(OUT + 6, 2)), (1, vec![1, 0]));
    assert_eq!(guest.call(29, &[3, OUT + 16, 4, 0, 0, 0]), Ok(Ok((1, 0))));
    let mut late = calling(230, &[OUT, 1, 5]);
    assert_eq!(guest.once(&mut late), Ok(Outcome::Wait));
    assert_eq!(guest.once(&mut late), Ok(Outcome::Wait));
    let over = Instant::from_nanos(guest.host.now().nanos().saturating_add(5_000_000));
    guest.host.sleep_until(over);
    assert_eq!(guest.once(&mut late), Ok(Outcome::Continue));
    assert_eq!((late.reg(Reg::Rax), guest.get(OUT + 6, 2)), (0, vec![0, 0]));
    // 届かなかった接続は、一度目が理由を、二度目はつながっていると答える
    assert_eq!(guest.call(97, &[2, 1, 0]), Ok(Ok((4, 0))));
    let mut refused = calling(98, &[4, DATA, 16]);
    assert_eq!(guest.once(&mut refused), Ok(Outcome::Wait));
    for (dialer, _) in guest.files.wire().dials() {
        guest.files.wire().unreached(dialer, Unreached::Refused);
    }
    assert_eq!(guest.once(&mut refused), Ok(Outcome::Continue));
    assert_eq!((refused.reg(Reg::Rax), refused.flags.any(Flags::CF)), (61, true));
    assert_eq!(guest.call(98, &[4, DATA, 16]), Ok(Err(56)));
}
