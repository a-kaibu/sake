// 成功の答えを置かない指定 (CQE_SKIP_SUCCESS) の付いた、何度も答える要求の場面。process.c が uring_provided.h の後に取り込む。

static void ring_quiet_accepts(struct ring_view *ring) {
    static const char local[] = "\1\0\0ring_quiet";
    sword server = call3(CALL_SOCKET, 1, 1, 0);
    number("bind", call3(CALL_BIND, (word)server, (word)local, sizeof local - 1));
    number("listen", call3(CALL_LISTEN, (word)server, 8, 0));
    sword first = call3(CALL_SOCKET, 1, 1, 0), second = call3(CALL_SOCKET, 1, 1, 0);
    number("first", call3(CALL_CONNECT, (word)first, (word)local, sizeof local - 1));
    ring_timed(ring, ring_flagged(ring_accept_of(server, ACCEPT_REPEATS), SKIPPED), 801);
    number("accepting", ring_enter(ring->fd, 1, 0, 0));
    ring_drain(ring);
    number("second", call3(CALL_CONNECT, (word)second, (word)local, sizeof local - 1));
    number("waited", ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain(ring);
    ring_now("cancel", ring, ring_cancel_of(801, -1, 0), 802);
    call3(CALL_CLOSE, (word)server, 0, 0);
    call3(CALL_CLOSE, (word)first, 0, 0);
    call3(CALL_CLOSE, (word)second, 0, 0);
    ring_now("not a socket", ring, ring_flagged(ring_accept_of(0, ACCEPT_REPEATS), SKIPPED), 803);
}

static void ring_quiet_receives(struct ring_view *ring) {
    int ends[2];
    call4(CALL_SOCKETPAIR, 1, 1, 0, (word)ends);
    ring_pool_clear();
    ring_now("provide", ring, ring_provide_of(ring_pool[0], 4, 4, 0, 9), 811);
    struct ring_request repeated = ring_flagged(ring_selecting(REQUEST(OP_RECV, .fd = ends[0], .priority = 2), 9), SKIPPED);
    ring_timed(ring, repeated, 812);
    number("receiving", ring_enter(ring->fd, 1, 0, 0));
    call3(CALL_WRITE, (word)ends[1], (word) "abcdef", 6);
    // 6.18 は残りがあれば unix でも `SOCK_NONEMPTY` を返すので、その旗は除いて読む。
    number("waited", ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain_unflagged(ring);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    number("closed", ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain(ring);
    ring_now("left over", ring, ring_unprovide_of(100, 9), 813);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
}

static void ring_quiet_timeouts(struct ring_view *ring) {
    ring_timed(ring, ring_flagged(ring_timeout_of(&ring_tick, 2, TIME_REPEATS), SKIPPED), 821);
    number("counted", ring_enter(ring->fd, 1, 0, 0));
    ring_pause(50);
    ring_drain(ring);
    ring_timed(ring, ring_flagged(ring_timeout_of(&ring_tick, 2, TIME_REPEATS | TIME_SUCCEEDS), SKIPPED), 822);
    number("succeeding", ring_enter(ring->fd, 1, 0, 0));
    ring_pause(50);
    ring_drain(ring);
}

static void ring_quiet_repeats(void) {
    struct ring_view ring;
    ring_open_view(&ring, 8, 0);
    ring_quiet_accepts(&ring);
    ring_quiet_receives(&ring);
    ring_quiet_timeouts(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}
