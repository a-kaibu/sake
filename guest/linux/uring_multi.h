// 何度も答える要求 (multishot) の場面。process.c が uring_waitall.h の後に取り込む。

enum { TIME_REPEATS = 64, ACCEPT_REPEATS = 1 };

static const struct ring_time ring_tick = {0, 1000000};

static struct ring_request ring_accept_of(sword fd, u32 priority) { return REQUEST(OP_ACCEPT, .fd = fd, .priority = priority); }

// 時刻の来るたびに `enter` の待ちは戻る。残りは、全て過ぎてから読む。
static void ring_repeating_times(struct ring_view *ring) {
    ring_timed(ring, ring_timeout_of(&ring_tick, 3, TIME_REPEATS), 401);
    number("three times", ring_enter(ring->fd, 1, 0, 0));
    ring_pause(50);
    ring_drain(ring);
    ring_timed(ring, ring_timeout_of(&ring_long_wait, 0, TIME_REPEATS | TIME_SUCCEEDS), 402);
    number("without end", ring_enter(ring->fd, 1, 2, RING_GETEVENTS));
    ring_drain(ring);
    ring_now("remove", ring, ring_removal(402), 403);
    ring_now("absolute", ring, ring_timeout_of(&ring_tick, 0, TIME_REPEATS | TIME_ABSOLUTE), 404);
    ring_timed(ring, ring_flagged(ring_timeout_of(&ring_tick, 2, TIME_REPEATS), LINKED), 405);
    ring_timed(ring, ring_nothing_to_do(), 406);
    number("linked", ring_enter(ring->fd, 2, 0, 0));
    ring_pause(50);
    ring_drain(ring);
}

// 完了の輪が一杯になれば、繰り返しはそこで終わる。
static void ring_repeats_until_full(void) {
    struct ring_view ring;
    ring_open_view(&ring, 2, 0);
    ring_timed(&ring, ring_timeout_of(&ring_tick, 0, TIME_REPEATS), 411);
    number("submitted", ring_enter(ring.fd, 1, 0, 0));
    ring_pause(100);
    ring_drain(&ring);
    number("the last", ring_enter(ring.fd, 0, 1, RING_GETEVENTS));
    ring_drain(&ring);
    ring_pause(20);
    ring_drain(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}

static void ring_repeating_accepts(struct ring_view *ring) {
    static const char local[] = "\1\0\0ring_multi";
    sword server = call3(CALL_SOCKET, 1, 1, 0);
    number("bind", call3(CALL_BIND, (word)server, (word)local, sizeof local - 1));
    number("listen", call3(CALL_LISTEN, (word)server, 8, 0));
    sword first = call3(CALL_SOCKET, 1, 1, 0), second = call3(CALL_SOCKET, 1, 1, 0), third = call3(CALL_SOCKET, 1, 1, 0);
    number("first", call3(CALL_CONNECT, (word)first, (word)local, sizeof local - 1));
    number("second", call3(CALL_CONNECT, (word)second, (word)local, sizeof local - 1));
    ring_timed(ring, ring_accept_of(server, ACCEPT_REPEATS), 421);
    number("two waiting", ring_enter(ring->fd, 1, 2, RING_GETEVENTS));
    ring_drain(ring);
    number("third", call3(CALL_CONNECT, (word)third, (word)local, sizeof local - 1));
    number("waited", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    ring_drain(ring);
    ring_now("cancel", ring, ring_cancel_of(421, -1, 0), 422);
    number("listener stays", call3(CALL_CLOSE, (word)server, 0, 0));
    call3(CALL_CLOSE, (word)first, 0, 0);
    call3(CALL_CLOSE, (word)second, 0, 0);
    call3(CALL_CLOSE, (word)third, 0, 0);
    ring_now("not a socket", ring, ring_accept_of(0, ACCEPT_REPEATS), 423);
    ring_now("not listening", ring, ring_accept_of(call3(CALL_SOCKET, 1, 1, 0), ACCEPT_REPEATS), 424);
}

static void ring_multishots(void) {
    struct ring_view ring;
    ring_open_view(&ring, 8, 0);
    ring_repeating_times(&ring);
    ring_repeating_accepts(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
    ring_repeats_until_full();
}
