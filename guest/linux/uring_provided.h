// 受け取り用のバッファの組 (PROVIDE_BUFFERS) から選ぶ読み書きの場面。process.c が uring_watch.h の後に取り込む。

enum { OP_PROVIDE = 31, OP_UNPROVIDE = 32, SELECT_BUFFER = 32 };

static char ring_pool[8][16];

static struct ring_request ring_provide_of(const void *at, u32 length, u32 count, u32 first, u32 group) {
    return REQUEST(OP_PROVIDE, .fd = (sword)count, .address = (word)at, .length = length, .offset = (int)first, .buffer_index = group);
}

static struct ring_request ring_unprovide_of(u32 count, u32 group) { return REQUEST(OP_UNPROVIDE, .fd = (sword)count, .buffer_index = group); }

// 読みか受け取りを、組 `group` から選んだバッファへ。
static struct ring_request ring_selecting(struct ring_request asked, u32 group) {
    asked.flags |= SELECT_BUFFER;
    asked.buffer_index = group;
    return asked;
}

static void ring_pool_clear(void) {
    for (int i = 0; i < 8; i++) for (int j = 0; j < 16; j++) ring_pool[i][j] = '.';
}

static void ring_pool_shown(int buffer) {
    for (int i = 0; i < 6; i++) number("byte", ring_pool[buffer][i]);
}

// 選んだ長さより短い読みは、連ねた次の要求を取り消す。
static void ring_linked_chosen(struct ring_view *ring) {
    int ends[2];
    ring_pipe(ends);
    ring_now("for links", ring, ring_provide_of(ring_pool[0], 4, 4, 80, 5), 661);
    for (int round = 0; round < 2; round++) {
        call3(CALL_WRITE, (word)ends[1], (word) "abcd", round == 0 ? 4 : 2);
        struct ring_request chained[2] = {ring_selecting(REQUEST(OP_READ, .fd = ends[0], .offset = -1, .offset_high = -1), 5), ring_nothing_to_do()};
        chained[0].flags |= LINKED;
        ring_chain("linked", ring, chained, 2, 2, 662);
    }
    ring_now("used by links", ring, ring_unprovide_of(100, 5), 664);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
}

static void ring_providing(struct ring_view *ring) {
    ring_now("no buffers", ring, ring_provide_of(ring_pool, 16, 0, 0, 1), 601);
    ring_now("too many", ring, ring_provide_of(ring_pool, 16, 70000, 0, 1), 602);
    ring_now("first id too large", ring, ring_provide_of(ring_pool, 16, 1, 70000, 1), 603);
    ring_now("ids past the end", ring, ring_provide_of(ring_pool, 16, 2, 65535, 1), 604);
    struct ring_request asked = ring_provide_of(ring_pool, 16, 1, 0, 1);
    asked.operation_flags = 1;
    ring_now("flagged", ring, asked, 605);
    ring_now("two", ring, ring_provide_of(ring_pool[0], 16, 2, 10, 1), 606);
    ring_now("two more", ring, ring_provide_of(ring_pool[2], 16, 2, 20, 1), 607);
    ring_now("remove none", ring, ring_unprovide_of(0, 1), 608);
    ring_now("remove of no group", ring, ring_unprovide_of(1, 9), 609);
    ring_now("remove one", ring, ring_unprovide_of(1, 1), 610);
    ring_now("remove too many", ring, ring_unprovide_of(100, 1), 611);
    ring_now("remove from empty", ring, ring_unprovide_of(1, 1), 612);
}

static void ring_choosing(struct ring_view *ring) {
    int ends[2];
    ring_pipe(ends);
    ring_pool_clear();
    ring_now("read without group", ring, ring_selecting(REQUEST(OP_READ, .fd = ends[0], .length = 4, .offset = -1), 3), 621);
    call3(CALL_WRITE, (word)ends[1], (word) "abcdefgh", 8);
    ring_now("read from none", ring, ring_selecting(REQUEST(OP_READ, .fd = ends[0], .length = 4, .offset = -1), 3), 622);
    ring_now("three", ring, ring_provide_of(ring_pool[0], 16, 3, 30, 3), 623);
    ring_now("read four", ring, ring_selecting(REQUEST(OP_READ, .fd = ends[0], .length = 4, .offset = -1), 3), 624);
    ring_pool_shown(0);
    ring_now("read zero length", ring, ring_selecting(REQUEST(OP_READ, .fd = ends[0], .offset = -1), 3), 625);
    ring_pool_shown(1);
    // 待ってから読めれば、その時に選ぶ。
    ring_now("read waits", ring, ring_selecting(REQUEST(OP_READ, .fd = ends[0], .length = 4, .offset = -1), 3), 626);
    call3(CALL_WRITE, (word)ends[1], (word) "ij", 2);
    number("arrived", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    ring_drain(ring);
    ring_pool_shown(2);
    call3(CALL_WRITE, (word)ends[1], (word) "kl", 2);
    ring_now("group is empty", ring, ring_selecting(REQUEST(OP_READ, .fd = ends[0], .length = 4, .offset = -1), 3), 627);
    ring_now("refill", ring, ring_provide_of(ring_pool[3], 16, 2, 40, 3), 628);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    ring_now("rest", ring, ring_selecting(REQUEST(OP_READ, .fd = ends[0], .length = 4, .offset = -1), 3), 629);
    ring_now("end of file", ring, ring_selecting(REQUEST(OP_READ, .fd = ends[0], .length = 4, .offset = -1), 3), 630);
    ring_now("after the end", ring, ring_unprovide_of(100, 3), 631);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    ring_now("write selects", ring, ring_selecting(REQUEST(OP_WRITE, .fd = 1, .length = 1, .offset = -1), 3), 632);
    ring_now("poll selects", ring, ring_selecting(ring_poll_of(0, WAIT_IN), 3), 633);
}

// 受け取りは、送った分をそのまま受け切る (残りがあるときの旗は版で違う)。
static void ring_receiving_chosen(struct ring_view *ring) {
    int ends[2];
    call4(CALL_SOCKETPAIR, 1, 1, 0, (word)ends);
    ring_pool_clear();
    ring_now("four", ring, ring_provide_of(ring_pool[0], 4, 4, 50, 4), 641);
    call3(CALL_WRITE, (word)ends[1], (word) "abcd", 4);
    ring_now("receive", ring, ring_selecting(REQUEST(OP_RECV, .fd = ends[0]), 4), 642);
    ring_pool_shown(0);
    call3(CALL_WRITE, (word)ends[1], (word) "ef", 2);
    ring_now("receive shorter", ring, ring_selecting(REQUEST(OP_RECV, .fd = ends[0], .length = 2), 4), 643);
    ring_pool_shown(0);
    call3(CALL_WRITE, (word)ends[1], (word) "gh", 2);
    ring_now("receive longer", ring, ring_selecting(REQUEST(OP_RECV, .fd = ends[0], .length = 100), 4), 644);
    ring_now("receive waits", ring, ring_selecting(REQUEST(OP_RECV, .fd = ends[0]), 4), 645);
    call3(CALL_WRITE, (word)ends[1], (word) "kl", 2);
    number("arrived", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    ring_drain(ring);
    ring_pool_shown(0);
    ring_now("again", ring, ring_provide_of(ring_pool[0], 4, 2, 60, 4), 650);
    // 全てを受ける指定は、選んだバッファを持ったまま続きを受ける。
    call3(CALL_WRITE, (word)ends[1], (word) "mn", 2);
    ring_now("wait all", ring, ring_selecting(REQUEST(OP_RECV, .fd = ends[0], .operation_flags = 0x100), 4), 651);
    call3(CALL_WRITE, (word)ends[1], (word) "op", 2);
    number("arrived", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    ring_drain(ring);
    ring_pool_shown(0);
    ring_now("waits to be canceled", ring, ring_selecting(REQUEST(OP_RECV, .fd = ends[0]), 4), 652);
    ring_now("cancel", ring, ring_cancel_of(652, -1, 0), 653);
    ring_now("kept after cancel", ring, ring_unprovide_of(100, 4), 654);
    ring_now("refill", ring, ring_provide_of(ring_pool[0], 4, 2, 70, 4), 655);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    ring_now("peer closed", ring, ring_selecting(REQUEST(OP_RECV, .fd = ends[0]), 4), 656);
    ring_now("kept at the end", ring, ring_unprovide_of(100, 4), 657);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
}

// 残りがあるかの旗 (SOCK_NONEMPTY) は、unix のソケットでは版で違うので除いて読む。
static void ring_drain_unflagged(struct ring_view *ring) {
    u32 head = ring_word(ring, ring->cq[O_HEAD]), tail = ring_word(ring, ring->cq[O_TAIL]);
    number("completions", (sword)(tail - head));
    for (; head != tail; head++) {
        volatile u32 *done = ring->rings + ring->cq[CQ_O_CQES] / 4 + (head & (ring->cq_entries - 1)) * 4;
        number("data", done[0]);
        number("result", (sword)(int)done[2]);
        number("flags", done[3] & ~4u);
    }
    ring->rings[ring->cq[O_HEAD] / 4] = head;
}

// 受け取るたびに答える受け取り。
static void ring_receiving_repeatedly(struct ring_view *ring) {
    int ends[2];
    call4(CALL_SOCKETPAIR, 1, 1, 0, (word)ends);
    ring_pool_clear();
    struct ring_request repeated = ring_selecting(REQUEST(OP_RECV, .fd = ends[0], .priority = 2), 6);
    struct ring_request asked = repeated;
    asked.flags = 0;
    ring_now("without a group", ring, asked, 671);
    asked = repeated;
    asked.operation_flags = 0x100;
    ring_now("waiting for all", ring, asked, 673);
    ring_now("for repeats", ring, ring_provide_of(ring_pool[0], 4, 4, 90, 6), 674);
    call3(CALL_WRITE, (word)ends[1], (word) "abcdefgh", 8);
    struct ring_request batch[2] = {repeated, ring_nothing_to_do()};
    for (u32 i = 0; i < 2; i++) {
        u32 slot = ring_word(ring, ring->sq[O_TAIL]) & (ring->sq_entries - 1);
        ring_put(ring, &batch[i]);
        ring->entries[slot * 16 + 8] = 675 + i;
    }
    number("data already there", ring_enter(ring->fd, 2, 3, RING_GETEVENTS));
    ring_drain_unflagged(ring);
    ring_pool_shown(0);
    call3(CALL_WRITE, (word)ends[1], (word) "ij", 2);
    number("arrived", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    ring_drain_unflagged(ring);
    // 組が空になれば ENOBUFS で終わる。
    call3(CALL_WRITE, (word)ends[1], (word) "klmnop", 6);
    number("ran out", ring_enter(ring->fd, 0, 2, RING_GETEVENTS));
    ring_drain_unflagged(ring);
    ring_now("refill repeats", ring, ring_provide_of(ring_pool[0], 4, 4, 100, 6), 677);
    ring_now("again", ring, repeated, 678);
    ring_now("cancel", ring, ring_cancel_of(678, -1, 0), 679);
    ring_now("again to the end", ring, repeated, 680);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    number("closed", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    ring_drain_unflagged(ring);
    ring_now("left over", ring, ring_unprovide_of(100, 6), 681);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
}

static void ring_provided(void) {
    struct ring_view ring;
    ring_open_view(&ring, 8, 0);
    ring_providing(&ring);
    ring_choosing(&ring);
    ring_receiving_chosen(&ring);
    ring_linked_chosen(&ring);
    ring_receiving_repeatedly(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}
