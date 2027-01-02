// 前の要求を待ってから始める指定 (IOSQE_IO_DRAIN) の場面。process.c が uring_quiet.h の後に取り込む。

enum { DRAINED = 2 };

// 答えを読まずに、列に積む。
static void ring_chain_kept(struct ring_view *ring, const struct ring_request *asked, u32 count, u32 data) {
    for (u32 i = 0; i < count; i++) {
        u32 slot = ring_word(ring, ring->sq[O_TAIL]) & (ring->sq_entries - 1);
        ring_put(ring, &asked[i]);
        ring->entries[slot * 16 + 8] = data + i;
    }
    number("submitted", ring_enter(ring->fd, count, 0, 0));
}

static void ring_waits_for(struct ring_view *ring, const char *name, int write_end, u32 count) {
    ring_send(write_end);
    number(name, ring_enter(ring->fd, 0, count, RING_GETEVENTS));
    ring_drain(ring);
}

// 前の要求の答えが全て置かれるまで始めない。待つ間に出した要求は後ろに並ぶ。
static void ring_drain_orders(struct ring_view *ring) {
    ring_chain("nothing before", ring, (struct ring_request[]){ring_flagged(ring_nothing_to_do(), DRAINED)}, 1, 1, 901);
    int first[2], second[2];
    ring_pipe(first);
    ring_pipe(second);
    struct ring_request batch[3] = {ring_read_from(first[0], 1), ring_flagged(ring_nothing_to_do(), DRAINED), ring_read_from(second[0], 1)};
    ring_chain("behind a read", ring, batch, 3, 0, 911);
    ring_chain("queued too", ring, (struct ring_request[]){ring_nothing_to_do()}, 1, 0, 921);
    ring_waits_for(ring, "first arrives", first[1], 3);
    ring_waits_for(ring, "second arrives", second[1], 1);
    // 鎖の途中で指せば、鎖の全てと、次の要求が待つ。
    struct ring_request chained[4] = {ring_read_from(first[0], 1), ring_flagged(ring_nothing_to_do(), LINKED), ring_flagged(ring_nothing_to_do(), DRAINED), ring_read_from(second[0], 1)};
    ring_chain("drain inside a chain", ring, chained, 4, 0, 931);
    ring_waits_for(ring, "first arrives", first[1], 3);
    ring_waits_for(ring, "second arrives", second[1], 1);
    ring_shut(first);
    ring_shut(second);
}

// 答えの列が一杯なら、置けなかった答えは終わりに数えない。
static void ring_drain_behind_overflow(void) {
    struct ring_view ring;
    ring_open_view(&ring, 2, 0);
    struct ring_request pair[2] = {ring_nothing_to_do(), ring_nothing_to_do()};
    ring_chain_kept(&ring, pair, 2, 941);
    ring_chain_kept(&ring, pair, 2, 951);
    ring_chain_kept(&ring, pair, 2, 961);
    struct ring_request drained[1] = {ring_flagged(ring_nothing_to_do(), DRAINED)};
    ring_chain_kept(&ring, drained, 1, 971);
    ring_drain(&ring);
    // (並んだ要求が置かれる時機は定まらないので、数で待つ)
    number("flushed", ring_enter(ring.fd, 0, 3, RING_GETEVENTS));
    ring_drain(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}

// 成功の答えを置かない要求を出した輪では使えない。
static void ring_drain_refusals(void) {
    struct ring_view ring;
    ring_open_view(&ring, 8, 0);
    struct ring_request batch[3] = {ring_flagged(ring_nothing_to_do(), SKIPPED), ring_flagged(ring_nothing_to_do(), DRAINED), ring_nothing_to_do()};
    ring_chain("after a skip", &ring, batch, 3, 0, 981);
    ring_chain("later", &ring, (struct ring_request[]){ring_flagged(ring_nothing_to_do(), DRAINED)}, 1, 0, 991);
    ring_chain("both at once", &ring, (struct ring_request[]){ring_flagged(ring_nothing_to_do(), DRAINED | SKIPPED)}, 1, 0, 995);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}

// 出したスレッドが終われば、並んだ要求は取り消される。
static void ring_drain_abandoned(struct ring_view *ring) {
    int ends[2];
    ring_pipe(ends);
    sword child = fork_process();
    if (child == 0) {
        struct ring_request batch[2] = {ring_poll_of(ends[0], WAIT_IN), ring_flagged(ring_nothing_to_do(), DRAINED)};
        ring_chain_kept(ring, batch, 2, 1001);
        leave(0);
    }
    reap(child);
    number("write", call3(CALL_WRITE, (word)ends[1], (word) "k", 1));
    // (取り消しが終了の時か起こした時かは定まらないので、二つの答えが揃うまで待ってから読む)
    while (ring_word(ring, ring->cq[O_TAIL]) - ring_word(ring, ring->cq[O_HEAD]) < 2) ring_enter(ring->fd, 0, 0, RING_GETEVENTS);
    ring_drain(ring);
    ring_shut(ends);
}

static void ring_drains(void) {
    struct ring_view ring;
    ring_open_view(&ring, 16, 0);
    ring_drain_orders(&ring);
    ring_drain_abandoned(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
    ring_drain_behind_overflow();
    ring_drain_refusals();
}
