// io_uring の連結の時間切れ (link timeout) の場面。process.c が uring_watch.h の後に取り込む。

enum { OP_LINK_TIMEOUT = 15, LINK_TIME_UPDATE = 16 };

static struct ring_request ring_guard_of(const struct ring_time *time, u32 flags) {
    return REQUEST(OP_LINK_TIMEOUT, .fd = -1, .address = (word)time, .length = 1, .operation_flags = flags);
}

// 受け付けの誤り。
static void ring_guard_rejections(struct ring_view *ring) {
    struct ring_request chained[4] = {ring_guard_of(&ring_short, 0), ring_nothing_to_do()};
    ring_chain("no head", ring, chained, 1, 1, 1);
    chained[0] = ring_flagged(ring_guard_of(&ring_short, 0), LINKED);
    ring_chain("no head linked", ring, chained, 2, 2, 11);
    chained[0] = ring_flagged(ring_nothing_to_do(), LINKED);
    chained[1] = ring_flagged(ring_guard_of(&ring_hour, 0), LINKED);
    chained[2] = ring_guard_of(&ring_hour, 0);
    ring_chain("two in a row", ring, chained, 3, 3, 21);
    chained[1] = ring_guard_of(&ring_negative, 0);
    ring_chain("negative", ring, chained, 2, 2, 31);
    chained[1] = ring_guard_of(&ring_hour, 1 << 7);
    ring_chain("unknown flag", ring, chained, 2, 2, 41);
    chained[1] = ring_guard_of(&ring_hour, 64);
    ring_chain("multishot", ring, chained, 2, 2, 51);
    chained[1] = ring_guard_of(&ring_hour, 0);
    chained[1].offset = 1;
    ring_chain("counted", ring, chained, 2, 2, 61);
    chained[1] = ring_guard_of((const void *)8, 0);
    ring_chain("time nowhere", ring, chained, 2, 2, 71);
    chained[1] = ring_guard_of(&ring_hour, 0);
    chained[1].length = 2;
    ring_chain("two times", ring, chained, 2, 2, 81);
}

// 前の要求がすぐに終わる。
static void ring_guard_inline(struct ring_view *ring) {
    struct ring_request chained[4] = {ring_flagged(ring_nothing_to_do(), LINKED), ring_guard_of(&ring_hour, 0)};
    ring_chain("guarded nothing", ring, chained, 2, 2, 101);
    chained[1] = ring_flagged(ring_guard_of(&ring_hour, 0), LINKED);
    chained[2] = ring_nothing_to_do();
    ring_chain("then another", ring, chained, 3, 3, 111);
    chained[0] = ring_flagged(ring_read_from(-1, 4), LINKED);
    ring_chain("failed head", ring, chained, 3, 3, 121);
    chained[0] = ring_flagged(ring_read_from(-1, 4), HARDLINKED);
    ring_chain("hard head", ring, chained, 3, 3, 131);
    chained[0] = ring_flagged(ring_nothing_to_do(), LINKED | SKIPPED);
    ring_chain("quiet head", ring, chained, 3, 2, 141);
    chained[0] = ring_flagged(ring_nothing_to_do(), LINKED);
    chained[1] = ring_flagged(ring_guard_of(&ring_hour, 0), LINKED | SKIPPED);
    ring_chain("quiet guard", ring, chained, 3, 2, 151);
    chained[0] = ring_flagged(ring_nothing_to_do(), LINKED);
    chained[1] = ring_flagged(ring_nothing_to_do(), LINKED);
    chained[2] = ring_guard_of(&ring_hour, 0);
    ring_chain("guarded second", ring, chained, 3, 3, 161);
    chained[0] = ring_flagged(ring_read_from(-1, 4), LINKED);
    ring_chain("failed before guarded", ring, chained, 3, 3, 171);
}

// 待つ要求が、時間切れより先に終わるか後になるか。
static void ring_guard_pipes(struct ring_view *ring) {
    int ends[2];
    ring_pipe(ends);
    struct ring_request chained[4] = {ring_flagged(ring_read_from(ends[0], 2), LINKED), ring_guard_of(&ring_short, 0)};
    ring_chain("read expires", ring, chained, 2, 2, 201);
    chained[0] = ring_flagged(ring_poll_of(ends[0], WAIT_IN), LINKED);
    ring_chain("poll expires", ring, chained, 2, 2, 211);
    chained[1] = ring_flagged(ring_guard_of(&ring_short, 0), LINKED);
    chained[2] = ring_nothing_to_do();
    ring_chain("expires before another", ring, chained, 3, 3, 221);
    chained[0] = ring_flagged(ring_poll_of(ends[0], WAIT_IN), HARDLINKED);
    ring_chain("expires hard", ring, chained, 3, 3, 231);
    chained[0] = ring_flagged(ring_poll_of(ends[0], WAIT_IN), LINKED | SKIPPED);
    ring_chain("expires quiet head", ring, chained, 3, 1, 241);
    chained[0] = ring_flagged(ring_poll_of(ends[0], WAIT_IN), LINKED);
    chained[1] = ring_flagged(ring_guard_of(&ring_short, TIME_SUCCEEDS), LINKED);
    ring_chain("expires as success", ring, chained, 3, 3, 251);
    chained[0] = ring_flagged(ring_read_from(ends[0], 2), LINKED);
    chained[1] = ring_flagged(ring_guard_of(&ring_hour, 0), LINKED);
    ring_chain("read first", ring, chained, 3, 0, 261);
    number("write", call3(CALL_WRITE, (word)ends[1], (word) "ab", 2));
    number("waited", ring_enter(ring->fd, 0, 3, RING_GETEVENTS));
    ring_drain(ring);
    chained[0] = ring_flagged(ring_read_from(ends[0], 10), LINKED);
    ring_chain("short read first", ring, chained, 3, 0, 271);
    number("write", call3(CALL_WRITE, (word)ends[1], (word) "c", 1));
    number("waited", ring_enter(ring->fd, 0, 3, RING_GETEVENTS));
    ring_drain(ring);
    number("write", call3(CALL_WRITE, (word)ends[1], (word) "de", 2));
    chained[0] = ring_flagged(ring_read_from(ends[0], 2), LINKED);
    ring_chain("ready read", ring, chained, 3, 3, 281);
    chained[0] = ring_flagged(ring_nothing_to_do(), LINKED);
    chained[1] = ring_flagged(ring_read_from(ends[0], 2), LINKED);
    chained[2] = ring_guard_of(&ring_short, 0);
    ring_chain("guarded second expires", ring, chained, 3, 3, 291);
    chained[0] = ring_flagged(ring_poll_of(ends[0], WAIT_IN), LINKED);
    chained[1] = ring_flagged(ring_guard_of(&ring_hour, 0), LINKED);
    chained[2] = ring_flagged(ring_read_from(ends[0], 2), LINKED);
    chained[3] = ring_guard_of(&ring_short, 0);
    ring_chain("two guards", ring, chained, 4, 0, 301);
    ring_send(ends[1]);
    number("waited", ring_enter(ring->fd, 0, 4, RING_GETEVENTS));
    ring_drain(ring);
    ring_shut(ends);
}

// 見張りの付け直しと取り消し。
static void ring_guard_changes(struct ring_view *ring) {
    int ends[2];
    ring_pipe(ends);
    struct ring_request chained[3] = {ring_flagged(ring_poll_of(ends[0], WAIT_IN), LINKED), ring_flagged(ring_guard_of(&ring_hour, 0), LINKED), ring_nothing_to_do()};
    ring_chain("armed", ring, chained, 3, 0, 401);
    ring_now("remove guard", ring, ring_removal(402), 411);
    ring_now("update as timeout", ring, ring_update(402, &ring_short, 0), 412);
    ring_now("update head", ring, ring_update(401, &ring_short, LINK_TIME_UPDATE), 413);
    ring_now("cancel guard", ring, ring_cancel_of(402, -1, 0), 414);
    ring_now("update guard", ring, ring_update(402, &ring_short, LINK_TIME_UPDATE), 415);
    number("waited", ring_enter(ring->fd, 0, 3, RING_GETEVENTS));
    ring_drain(ring);
    ring_chain("armed again", ring, chained, 3, 0, 421);
    ring_now("cancel head", ring, ring_cancel_of(421, -1, 0), 431);
    number("waited", ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain(ring);
    ring_chain("removable", ring, chained, 3, 0, 441);
    ring_now("remove poll", ring, REQUEST(OP_POLL_REMOVE, .fd = -1, .address = 441), 451);
    number("waited", ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain(ring);
    chained[0] = ring_flagged(ring_timeout_of(&ring_hour, 0, 0), LINKED);
    chained[1] = ring_flagged(ring_guard_of(&ring_short, 0), LINKED);
    ring_chain("guarded timeout", ring, chained, 3, 3, 461);
    chained[0] = ring_flagged(ring_timeout_of(&ring_short, 0, 0), LINKED);
    chained[1] = ring_flagged(ring_guard_of(&ring_hour, 0), LINKED);
    ring_chain("timeout first", ring, chained, 3, 3, 471);
    ring_shut(ends);
}

// 見張りの旗が、後ろのつながりと答えに効くか。
static void ring_guard_flags(struct ring_view *ring) {
    int ends[2];
    ring_pipe(ends);
    struct ring_request chained[3] = {ring_flagged(ring_read_from(-1, 4), LINKED), ring_flagged(ring_guard_of(&ring_hour, 0), HARDLINKED), ring_nothing_to_do()};
    ring_chain("hard guard after failure", ring, chained, 3, 3, 501);
    chained[0] = ring_flagged(ring_nothing_to_do(), LINKED);
    ring_chain("hard guard after success", ring, chained, 3, 3, 511);
    chained[0] = ring_flagged(ring_poll_of(ends[0], WAIT_IN), LINKED);
    chained[1] = ring_flagged(ring_guard_of(&ring_short, 0), LINKED | SKIPPED);
    ring_chain("quiet guard expires", ring, chained, 3, 2, 521);
    number("nothing more", ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain(ring);
    ring_shut(ends);
}

// 見張りの答えは、数で終わる時間切れの数に入る。
static void ring_guard_counted(struct ring_view *ring) {
    struct ring_request chained[2] = {ring_flagged(ring_nothing_to_do(), LINKED), ring_guard_of(&ring_hour, 0)};
    ring_timed(ring, ring_timeout_of(&ring_hour, 2, 0), 601);
    number("counting", ring_enter(ring->fd, 1, 0, 0));
    ring_chain("counted", ring, chained, 2, 0, 611);
    number("after counting", ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain(ring);
}

// 繰り返し答える要求の見張りは、時間が来るまで残る。
static void ring_guard_repeated(struct ring_view *ring) {
    int ends[2];
    ring_pipe(ends);
    struct ring_request asked = ring_poll_of(ends[0], WAIT_IN);
    asked.length = POLL_REPEATS;
    struct ring_request chained[3] = {ring_flagged(asked, LINKED), ring_flagged(ring_guard_of(&ring_long_wait, 0), LINKED), ring_nothing_to_do()};
    ring_chain("repeated poll", ring, chained, 3, 0, 701);
    ring_send(ends[1]);
    number("first", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    ring_drain(ring);
    number("expired", ring_enter(ring->fd, 0, 3, RING_GETEVENTS));
    ring_drain(ring);
    ring_shut(ends);
}

// 複数の見張りの鎖の答えの順、まとめての取り消し、ほかの時間切れと混ざる順。
static void ring_guard_orders(struct ring_view *ring) {
    int ends[2];
    ring_pipe(ends);
    struct ring_request chained[7] = {ring_flagged(ring_nothing_to_do(), LINKED), ring_guard_of(&ring_hour, 0), ring_nothing_to_do(), ring_flagged(ring_read_from(-1, 4), LINKED), ring_flagged(ring_guard_of(&ring_hour, 0), LINKED), ring_nothing_to_do(), ring_nothing_to_do()};
    ring_chain("two guarded chains", ring, chained, 7, 7, 801);
    chained[0] = ring_flagged(ring_nothing_to_do(), LINKED);
    chained[1] = ring_flagged(ring_guard_of(&ring_hour, 0), LINKED);
    chained[2] = ring_flagged(ring_nothing_to_do(), LINKED);
    chained[3] = ring_flagged(ring_guard_of(&ring_hour, 0), LINKED);
    chained[4] = ring_nothing_to_do();
    ring_chain("guards along a chain", ring, chained, 5, 5, 811);
    chained[0] = ring_flagged(ring_poll_of(ends[0], WAIT_IN), LINKED);
    chained[1] = ring_guard_of(&ring_hour, 0);
    chained[2] = ring_flagged(ring_poll_of(ends[0], WAIT_IN), LINKED);
    chained[3] = ring_guard_of(&ring_hour, 0);
    ring_chain("two waiting", ring, chained, 4, 0, 821);
    ring_now("cancel everything", ring, ring_cancel_of(0, -1, 5), 831);
    number("waited", ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain(ring);
    chained[0] = ring_flagged(ring_poll_of(ends[0], WAIT_IN), LINKED);
    chained[1] = ring_guard_of(&ring_short, 0);
    chained[2] = ring_timeout_of(&ring_long_wait, 0, 0);
    ring_chain("guard before a timeout", ring, chained, 3, 3, 841);
    chained[1] = ring_guard_of(&ring_long_wait, 0);
    chained[2] = ring_timeout_of(&ring_short, 0, 0);
    ring_chain("guard after a timeout", ring, chained, 3, 3, 851);
    number("the guard later", ring_enter(ring->fd, 0, 2, RING_GETEVENTS));
    ring_drain(ring);
    chained[1] = ring_guard_of(&ring_short, TIME_ABSOLUTE);
    ring_chain("past guard", ring, chained, 2, 2, 861);
    chained[1] = ring_guard_of(&ring_nothing, 0);
    ring_chain("no time left", ring, chained, 2, 2, 871);
    ring_shut(ends);
}

static void ring_guards(void) {
    struct ring_view ring;
    ring_open_view(&ring, 16, 0);
    ring_guard_rejections(&ring);
    ring_guard_inline(&ring);
    ring_guard_pipes(&ring);
    ring_guard_changes(&ring);
    ring_guard_flags(&ring);
    ring_guard_counted(&ring);
    ring_guard_repeated(&ring);
    ring_guard_orders(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}
