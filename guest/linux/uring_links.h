// io_uring の連ねた要求 (link / hardlink) の場面。process.c が uring_buffers.h の後に取り込む。

enum { LINKED = 4, HARDLINKED = 8, SKIPPED = 64 };

static struct ring_request ring_flagged(struct ring_request asked, u32 flags) {
    asked.flags |= flags;
    return asked;
}

static struct ring_request ring_nothing_to_do(void) { return REQUEST(0, .fd = -1); }

static struct ring_request ring_read_from(sword fd, u32 length) { return REQUEST(OP_READ, .fd = fd, .offset = -1, .offset_high = -1, .address = (word)ring_buffer, .length = length); }

// 並びを番号 `data` から順に出し、`wait` 件の答えを待って読む。
static void ring_chain(const char *name, struct ring_view *ring, const struct ring_request *asked, u32 count, u32 wait, u32 data) {
    for (u32 i = 0; i < count; i++) {
        u32 slot = ring_word(ring, ring->sq[O_TAIL]) & (ring->sq_entries - 1);
        ring_put(ring, &asked[i]);
        ring->entries[slot * 16 + 8] = data + i;
    }
    number(name, ring_enter(ring->fd, count, wait, wait ? RING_GETEVENTS : 0));
    ring_drain(ring);
}

static void ring_link_orders(struct ring_view *ring) {
    struct ring_request chained[5] = {ring_flagged(ring_nothing_to_do(), LINKED), ring_flagged(ring_nothing_to_do(), LINKED), ring_nothing_to_do(), ring_flagged(ring_nothing_to_do(), LINKED), ring_nothing_to_do()};
    ring_chain("two chains", ring, chained, 5, 5, 1);
    chained[0] = ring_flagged(ring_read_from(-1, 4), LINKED);
    ring_chain("failed head", ring, chained, 3, 3, 11);
    chained[0] = ring_flagged(ring_read_from(-1, 4), HARDLINKED);
    ring_chain("hard link", ring, chained, 3, 3, 21);
    chained[0] = ring_flagged(ring_nothing_to_do(), LINKED);
    chained[1] = ring_flagged(ring_read_from(-1, 4), HARDLINKED);
    ring_chain("failed middle", ring, chained, 3, 3, 31);
    ring_chain("unfinished chain", ring, chained, 1, 1, 41);
}

static void ring_link_lengths(struct ring_view *ring) {
    int ends[2];
    ring_pipe(ends);
    struct ring_request chained[2] = {ring_flagged(ring_read_from(ends[0], 10), LINKED), ring_nothing_to_do()};
    number("write", call3(CALL_WRITE, (word)ends[1], (word) "abc", 3));
    ring_chain("short read", ring, chained, 2, 2, 51);
    number("write", call3(CALL_WRITE, (word)ends[1], (word) "abc", 3));
    chained[0] = ring_flagged(ring_read_from(ends[0], 3), LINKED);
    ring_chain("whole read", ring, chained, 2, 2, 61);
    chained[0] = ring_flagged(REQUEST(OP_SYNC, .fd = ends[0]), LINKED);
    ring_chain("sync of a pipe", ring, chained, 2, 2, 71);
    chained[0] = ring_flagged(ring_read_from(ends[0], 2), LINKED);
    ring_chain("read that waits", ring, chained, 2, 0, 81);
    number("write", call3(CALL_WRITE, (word)ends[1], (word) "de", 2));
    number("waited", ring_enter(ring->fd, 0, 2, RING_GETEVENTS));
    ring_drain(ring);
    ring_shut(ends);
}

static void ring_link_skips(struct ring_view *ring) {
    struct ring_request chained[3] = {ring_flagged(ring_nothing_to_do(), LINKED | SKIPPED), ring_flagged(ring_nothing_to_do(), LINKED), ring_nothing_to_do()};
    ring_chain("quiet head", ring, chained, 3, 2, 91);
    chained[0] = ring_flagged(ring_nothing_to_do(), LINKED);
    chained[1] = ring_flagged(ring_nothing_to_do(), LINKED | SKIPPED);
    ring_chain("quiet middle", ring, chained, 3, 2, 101);
    chained[0] = ring_flagged(ring_read_from(-1, 4), LINKED | SKIPPED);
    chained[1] = ring_flagged(ring_nothing_to_do(), LINKED);
    ring_chain("quiet head fails", ring, chained, 3, 1, 111);
    chained[0] = ring_flagged(ring_nothing_to_do(), LINKED);
    chained[1] = ring_flagged(ring_read_from(-1, 4), LINKED | SKIPPED);
    ring_chain("quiet middle fails", ring, chained, 3, 2, 121);
}

// 受け付けの誤りは、鎖の全てを行わせない。
static void ring_link_rejections(struct ring_view *ring) {
    struct ring_request bad = REQUEST(OP_SYNC, .fd = -1, .operation_flags = 16);
    struct ring_request chained[3] = {ring_flagged(bad, LINKED), ring_nothing_to_do(), ring_nothing_to_do()};
    ring_chain("bad head", ring, chained, 3, 3, 131);
    chained[0] = ring_flagged(ring_nothing_to_do(), LINKED);
    chained[1] = ring_flagged(bad, LINKED);
    ring_chain("bad middle", ring, chained, 3, 3, 141);
    chained[1] = bad;
    ring_chain("bad tail", ring, chained, 3, 2, 151);
    number("the rest", ring_enter(ring->fd, 1, 1, RING_GETEVENTS));
    ring_drain(ring);
    chained[0] = ring_flagged(ring_nothing_to_do(), LINKED | SKIPPED);
    ring_chain("bad after a quiet head", ring, chained, 2, 1, 161);
    chained[0] = ring_flagged(ring_nothing_to_do(), LINKED);
    chained[1] = ring_timeout_of(&ring_negative, 0, 0);
    ring_chain("bad time", ring, chained, 2, 2, 171);
}

static void ring_link_times(struct ring_view *ring) {
    struct ring_request chained[3] = {ring_flagged(ring_timeout_of(&ring_short, 0, 0), LINKED), ring_nothing_to_do(), ring_nothing_to_do()};
    ring_chain("expired", ring, chained, 2, 2, 181);
    chained[0] = ring_flagged(ring_timeout_of(&ring_short, 0, TIME_SUCCEEDS), LINKED);
    ring_chain("expired as success", ring, chained, 2, 2, 191);
    chained[0] = ring_flagged(ring_timeout_of(&ring_short, 0, TIME_SUCCEEDS), LINKED | SKIPPED);
    ring_chain("expired quietly", ring, chained, 2, 1, 201);
    chained[0] = ring_flagged(ring_timeout_of(&ring_short, 0, 0), HARDLINKED);
    ring_chain("expired and hard", ring, chained, 2, 2, 211);
    chained[0] = ring_flagged(ring_timeout_of(&ring_hour, 0, 0), LINKED);
    ring_chain("waiting an hour", ring, chained, 2, 0, 221);
    ring_now("remove", ring, ring_removal(221), 223);
    chained[0] = ring_flagged(ring_timeout_of(&ring_hour, 1, 0), LINKED);
    ring_chain("waiting for one", ring, chained, 2, 0, 231);
    ring_now("counted", ring, ring_nothing_to_do(), 233);
    number("after counting", ring_enter(ring->fd, 0, 0, RING_GETEVENTS));
    ring_drain(ring);
}

static void ring_link_waits(struct ring_view *ring) {
    int ends[2];
    char byte;
    ring_pipe(ends);
    struct ring_request chained[3] = {ring_flagged(ring_poll_of(ends[0], WAIT_IN), LINKED), ring_flagged(ring_poll_of(ends[1], WAIT_OUT), LINKED), ring_nothing_to_do()};
    ring_chain("poll", ring, chained, 3, 0, 241);
    ring_send(ends[1]);
    number("waited", ring_enter(ring->fd, 0, 3, RING_GETEVENTS));
    ring_drain(ring);
    call3(CALL_READ, (word)ends[0], (word)&byte, 1);
    chained[1] = ring_nothing_to_do();
    ring_chain("poll again", ring, chained, 2, 0, 251);
    ring_now("cancel", ring, ring_cancel_of(251, -1, 0), 253);
    ring_shut(ends);
    ring_pair(ends, 1);
    chained[0] = ring_flagged(ring_recv_of(ends[0], 4, 0), LINKED);
    ring_chain("receive some", ring, chained, 2, 0, 271);
    number("some", call3(CALL_WRITE, (word)ends[1], (word) "ef", 2));
    number("waited", ring_enter(ring->fd, 0, 2, RING_GETEVENTS));
    ring_drain(ring);
    ring_shut(ends);
}

static void ring_links(void) {
    struct ring_view ring;
    ring_open_view(&ring, 16, 0);
    ring_link_orders(&ring);
    ring_link_lengths(&ring);
    ring_link_skips(&ring);
    ring_link_rejections(&ring);
    ring_link_times(&ring);
    ring_link_waits(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}
