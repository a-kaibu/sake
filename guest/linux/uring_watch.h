// 何度も答える poll (IORING_POLL_ADD_MULTI) の場面。process.c が uring_multi.h の後に取り込む。

enum { POLL_REPEATS = 1, WAIT_ERR_HUP = 0x18 };

static struct ring_request ring_watch_of(sword fd, u32 events) { return REQUEST(OP_POLL_ADD, .fd = fd, .operation_flags = events, .length = POLL_REPEATS); }

// 出さずに、書き込んで、答えを読む。
static void ring_written(const char *name, struct ring_view *ring, sword fd) {
    ring_send(fd);
    number(name, ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain(ring);
}

static void ring_watching_pipe(struct ring_view *ring) {
    int ends[2];
    char bytes[64];
    ring_pipe(ends);
    ring_now("watch empty", ring, ring_watch_of(ends[0], WAIT_IN), 501);
    ring_written("first write", ring, ends[1]);
    ring_written("unread write", ring, ends[1]);
    number("read all", call3(CALL_READ, (word)ends[0], (word)bytes, sizeof bytes));
    number("nothing", ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain(ring);
    ring_written("again", ring, ends[1]);
    ring_now("single beside", ring, ring_poll_of(ends[0], WAIT_IN), 502);
    number("read", call3(CALL_READ, (word)ends[0], (word)bytes, sizeof bytes));
    ring_now("single waiting", ring, ring_poll_of(ends[0], WAIT_IN), 503);
    ring_now("second watch", ring, ring_watch_of(ends[0], WAIT_IN), 504);
    ring_written("three wake", ring, ends[1]);
    ring_now("remove second", ring, REQUEST(OP_POLL_REMOVE, .fd = -1, .address = 504), 505);
    number("read", call3(CALL_READ, (word)ends[0], (word)bytes, sizeof bytes));
    ring_timed(ring, REQUEST(OP_WRITE, .fd = ends[1], .address = (word) "ab", .length = 2, .offset = -1), 506);
    ring_timed(ring, REQUEST(OP_WRITE, .fd = ends[1], .address = (word) "cd", .length = 2, .offset = -1), 507);
    number("two writes at once", ring_enter(ring->fd, 2, 0, RING_GETEVENTS));
    ring_drain(ring);
    number("read", call3(CALL_READ, (word)ends[0], (word)bytes, sizeof bytes));
    ring_timed(ring, REQUEST(OP_WRITE, .fd = ends[1], .address = (word) "ab", .length = 2, .offset = -1), 508);
    ring_timed(ring, REQUEST(OP_READ, .fd = ends[0], .address = (word)bytes, .length = 2, .offset = -1), 509);
    number("taken before seen", ring_enter(ring->fd, 2, 0, RING_GETEVENTS));
    ring_drain(ring);
    ring_now("change data", ring, REQUEST(OP_POLL_REMOVE, .fd = -1, .address = 501, .offset = 510, .length = POLL_UPDATE_DATA), 511);
    ring_written("with the new data", ring, ends[1]);
    ring_now("change events", ring, REQUEST(OP_POLL_REMOVE, .fd = -1, .address = 510, .length = POLL_UPDATE_EVENTS | POLL_REPEATS, .operation_flags = WAIT_OUT), 512);
    ring_written("no longer reading", ring, ends[1]);
    ring_now("back to reading", ring, REQUEST(OP_POLL_REMOVE, .fd = -1, .address = 510, .length = POLL_UPDATE_EVENTS, .operation_flags = WAIT_IN), 513);
    number("writer closes", call3(CALL_CLOSE, (word)ends[1], 0, 0));
    number("hang up", ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain(ring);
    ring_now("cancel", ring, ring_cancel_of(510, -1, 0), 514);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
}

// ソケットは、起こした側の旗をそのまま答える。
static void ring_watching_socket(struct ring_view *ring) {
    int ends[2];
    char bytes[16];
    call4(CALL_SOCKETPAIR, 1, 1, 0, (word)ends);
    ring_now("watch both ways", ring, ring_watch_of(ends[0], WAIT_IN | WAIT_OUT), 541);
    ring_written("peer writes", ring, ends[1]);
    number("read", call3(CALL_READ, (word)ends[0], (word)bytes, sizeof bytes));
    number("after the read", ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain(ring);
    number("peer closes", call3(CALL_CLOSE, (word)ends[1], 0, 0));
    number("peer gone", ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain(ring);
    ring_now("cancel socket", ring, ring_cancel_of(541, -1, 0), 542);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    sword counter = call3(CALL_EVENTFD, 0, 0, 0);
    u32 one[2] = {1, 0};
    ring_now("watch counter", ring, ring_watch_of(counter, WAIT_IN | WAIT_OUT), 543);
    number("add", call3(CALL_WRITE, (word)counter, (word)one, 8));
    number("added", ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain(ring);
    number("take", call3(CALL_READ, (word)counter, (word)one, 8));
    number("taken", ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain(ring);
    ring_now("cancel counter", ring, ring_cancel_of(543, -1, 0), 544);
    call3(CALL_CLOSE, (word)counter, 0, 0);
}

static void ring_watching_others(struct ring_view *ring) {
    int ends[2];
    struct ring_request asked;
    ring_pipe(ends);
    ring_now("writable", ring, ring_watch_of(ends[1], WAIT_OUT), 521);
    ring_written("written", ring, ends[1]);
    ring_now("cancel writable", ring, ring_cancel_of(521, -1, 0), 522);
    asked = ring_watch_of(ends[0], WAIT_IN);
    asked.flags = SKIPPED;
    ring_now("quiet", ring, asked, 523);
    ring_shut(ends);
    sword file = call3(CALL_OPENAT, (word)-100, (word) "/dev/null", 2);
    ring_now("not waitable", ring, ring_watch_of(file, WAIT_IN | WAIT_OUT), 524);
    ring_now("not waitable for nothing", ring, ring_watch_of(file, WAIT_PRI), 525);
    call3(CALL_CLOSE, (word)file, 0, 0);
    struct ring_view other;
    ring_open_view(&other, 4, 0);
    ring_now("other ring", ring, ring_watch_of(other.fd, WAIT_IN), 526);
    ring_now("its answer", &other, ring_nothing_to_do(), 527);
    number("heard", ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain(ring);
    ring_now("its second answer", &other, ring_nothing_to_do(), 528);
    number("deaf", ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain(ring);
    ring_now("gone", ring, ring_cancel_of(526, -1, 0), 529);
    // 受け付けたときに起きていたものは、残る。
    ring_now("ready ring", ring, ring_watch_of(other.fd, WAIT_IN), 530);
    ring_now("third answer", &other, ring_nothing_to_do(), 532);
    number("heard once", ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain(ring);
    ring_now("gone too", ring, ring_cancel_of(530, -1, 0), 533);
    ring_timed(&other, ring_nothing_to_do(), 534);
    number("left unread", ring_enter(other.fd, 1, 0, 0));
    ring_now("already ready", ring, ring_watch_of(other.fd, WAIT_IN), 535);
    ring_now("one more", &other, ring_nothing_to_do(), 536);
    number("heard after", ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain(ring);
    ring_now("and gone", ring, ring_cancel_of(535, -1, 0), 537);
    call3(CALL_CLOSE, (word)other.fd, 0, 0);
}

// 完了の輪が一杯になれば、繰り返しはそこで終わる。
static void ring_watches_until_full(void) {
    struct ring_view ring;
    int ends[2];
    ring_open_view(&ring, 2, 0);
    ring_pipe(ends);
    ring_timed(&ring, ring_watch_of(ends[0], WAIT_IN), 531);
    number("submitted", ring_enter(ring.fd, 1, 0, 0));
    for (int i = 0; i < 6; i++) ring_send(ends[1]);
    ring_drain(&ring);
    number("the last", ring_enter(ring.fd, 0, 0, RING_GETEVENTS));
    ring_drain(&ring);
    ring_written("over", &ring, ends[1]);
    ring_shut(ends);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}

static void ring_watches(void) {
    struct ring_view ring;
    ring_open_view(&ring, 8, 0);
    ring_watching_pipe(&ring);
    ring_watching_socket(&ring);
    ring_watching_others(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
    ring_watches_until_full();
}
