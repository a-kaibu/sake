// 受け取り用のバッファの組 (PROVIDE_BUFFERS) から選ぶ読み書きの場面。process.c が uring_watch.h の後に取り込む。

enum { OP_READV = 1, OP_PROVIDE = 31, OP_UNPROVIDE = 32, SELECT_BUFFER = 32 };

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
    // (番号の小さい組は、版によって渡す前から在る)
    ring_now("remove of no group", ring, ring_unprovide_of(1, 900), 609);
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

// ゲストのメモリの輪から選ぶ組。
static struct ring_element { u32 address, high, length; unsigned short id, tail; } ring_chosen[4] __attribute__((aligned(4096)));

static void ring_offer(u32 slot, const char *at, u32 length, u32 id) {
    volatile struct ring_element *element = &ring_chosen[slot & 3];
    element->address = (word)at;
    element->high = 0;
    element->length = length;
    element->id = (unsigned short)id;
}

static void ring_registering(struct ring_view *ring, const char *name, u32 operation, u32 group, u32 entries, u32 flags) {
    struct { u32 address, high, entries; unsigned short group, flags; u32 reserved[6]; } asked = {(word)ring_chosen, 0, entries, (unsigned short)group, (unsigned short)flags, {0}};
    if (operation != 22) { asked.address = 0; asked.entries = 0; }
    number(name, call4(CALL_RING_REGISTER, (word)ring->fd, operation, (word)&asked, 1));
}

static void ring_status(struct ring_view *ring, const char *name, u32 group) {
    u32 asked[10] = {group};
    number(name, call4(CALL_RING_REGISTER, (word)ring->fd, 26, (word)asked, 1));
    number("head", asked[1]);
}

static void ring_from_a_ring(struct ring_view *ring) {
    int ends[2];
    ring_pipe(ends);
    ring_pool_clear();
    ring_registering(ring, "not a power of two", 22, 7, 3, 0);
    ring_registering(ring, "no entries", 22, 7, 0, 0);
    ring_registering(ring, "unknown flags", 22, 7, 4, 8);
    ring_registering(ring, "unregister nothing", 23, 7000, 0, 0);
    ring_status(ring, "status of nothing", 7000);
    ring_registering(ring, "register", 22, 7, 4, 0);
    ring_registering(ring, "register again", 22, 7, 4, 0);
    ring_status(ring, "status", 7);
    ring_now("provide to a ring", ring, ring_provide_of(ring_pool[0], 16, 1, 0, 7), 701);
    ring_now("remove from a ring", ring, ring_unprovide_of(1, 7), 702);
    call3(CALL_WRITE, (word)ends[1], (word) "abcdefghij", 10);
    struct ring_request asked = ring_selecting(REQUEST(OP_READ, .fd = ends[0], .length = 4, .offset = -1), 7);
    ring_now("empty ring", ring, asked, 703);
    ring_offer(0, ring_pool[0], 16, 3);
    ring_offer(1, ring_pool[1], 16, 5);
    __atomic_store_n(&ring_chosen[0].tail, 2, __ATOMIC_RELEASE);
    ring_now("first", ring, asked, 704);
    ring_pool_shown(0);
    ring_now("second", ring, asked, 705);
    ring_pool_shown(1);
    ring_now("used up", ring, asked, 706);
    ring_status(ring, "status after", 7);
    // 待ってから読めれば、その時に足したものを選ぶ。
    ring_now("drain", ring, REQUEST(OP_READ, .fd = ends[0], .address = (word)ring_pool[7], .length = 2, .offset = -1), 707);
    ring_offer(2, ring_pool[2], 16, 9);
    __atomic_store_n(&ring_chosen[0].tail, 3, __ATOMIC_RELEASE);
    ring_now("waits", ring, asked, 708);
    call3(CALL_WRITE, (word)ends[1], (word) "kl", 2);
    number("arrived", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    ring_drain(ring);
    ring_pool_shown(2);
    ring_registering(ring, "unregister", 23, 7, 0, 0);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    ring_registering(ring, "register for the end", 22, 8, 4, 0);
}

// 組から選ぶ readv と recvmsg。`struct iovec` は長さだけを使う。
static void ring_listing(struct ring_view *ring) {
    static struct { word base, length; } pieces[2];
    static struct { word name, name_length, pieces, count, control, control_length, flags; } header;
    int ends[2];
    call4(CALL_SOCKETPAIR, 1, 1, 0, (word)ends);
    ring_pool_clear();
    ring_now("for lists", ring, ring_provide_of(ring_pool[0], 8, 8, 0, 11), 801);
    struct ring_request listed = ring_selecting(REQUEST(OP_READV, .fd = ends[0], .address = (word)pieces, .length = 2, .offset = -1, .offset_high = -1), 11);
    ring_now("two vectors", ring, listed, 802);
    listed.length = 1;
    pieces[0].length = 3;
    call3(CALL_WRITE, (word)ends[1], (word) "abcde", 5);
    ring_now("readv", ring, listed, 804);
    ring_pool_shown(0);
    pieces[0].length = 0;
    call3(CALL_WRITE, (word)ends[1], (word) "xy", 2);
    ring_now("readv any length", ring, listed, 805);
    ring_pool_shown(0);
    header.pieces = (word)pieces, header.count = 2, header.flags = 123;
    struct ring_request message = ring_selecting(REQUEST(OP_RECVMSG, .fd = ends[0], .address = (word)&header), 11);
    ring_now("two entries", ring, message, 806);
    header.count = 1, pieces[0].length = 2;
    call3(CALL_WRITE, (word)ends[1], (word) "fg", 2);
    ring_now("recvmsg", ring, message, 807);
    number("message flags", header.flags);
    ring_pool_shown(1);
    header.count = 0;
    ring_now("recvmsg no entries waits", ring, message, 809);
    call3(CALL_WRITE, (word)ends[1], (word) "ij", 2);
    number("arrived", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    ring_drain(ring);
    ring_pool_shown(2);
    header.count = 1, pieces[0].length = 4;
    message.operation_flags = 0x100;
    call3(CALL_WRITE, (word)ends[1], (word) "kl", 2);
    ring_now("recvmsg wait all", ring, message, 810);
    call3(CALL_WRITE, (word)ends[1], (word) "mn", 2);
    number("arrived", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    ring_drain(ring);
    ring_now("lists left", ring, ring_unprovide_of(100, 11), 812);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
}

// カーネルが取った輪 (IOU_PBUF_RING_MMAP) を mmap して選ぶ組。
static void ring_kernel_registering(struct ring_view *ring, const char *name, u32 group, u32 entries) {
    struct { u32 address, high, entries; unsigned short group, flags; u32 reserved[6]; } asked = {0, 0, entries, (unsigned short)group, 1, {0}};
    number(name, call4(CALL_RING_REGISTER, (word)ring->fd, 22, (word)&asked, 1));
}

static void ring_from_the_kernel(struct ring_view *ring) {
    enum { BUFFER_RINGS_AT = 0x80000000 };
    int ends[2];
    ring_pipe(ends);
    ring_pool_clear();
    ring_kernel_registering(ring, "kernel ring", 12, 4);
    ring_kernel_registering(ring, "kernel ring again", 12, 4);
    ring_registering(ring, "given over kernel", 22, 12, 4, 0);
    ring_status(ring, "status of kernel ring", 12);
    struct ring_element *shared = (struct ring_element *)ring_mapped(ring->fd, 4096, 3, BUFFER_RINGS_AT + (12u << 16));
    number("mapped", (word)shared < (word)-4096);
    call3(CALL_WRITE, (word)ends[1], (word) "mnopqr", 6);
    struct ring_request asked = ring_selecting(REQUEST(OP_READ, .fd = ends[0], .length = 4, .offset = -1), 12);
    ring_now("empty kernel ring", ring, asked, 901);
    for (u32 i = 0; i < 2; i++) shared[i].address = (word)ring_pool[i], shared[i].length = 16, shared[i].id = (unsigned short)(20 + i);
    __atomic_store_n(&shared[0].tail, 2, __ATOMIC_RELEASE);
    ring_now("kernel first", ring, asked, 902);
    ring_pool_shown(0);
    ring_now("kernel second", ring, asked, 903);
    ring_pool_shown(1);
    ring_status(ring, "status after kernel", 12);
    ring_registering(ring, "unregister kernel", 23, 12, 0, 0);
    number("kept id", shared[0].id);
    ring_kernel_registering(ring, "kernel for the end", 14, 8);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
}

// 繰り返す recvmsg。バッファには見出し (4 語)、名前の場所、補助の内容の場所、本体の順に置く。
static char ring_framed_pool[8][64];

static void ring_framed_shown(int buffer, u32 before) {
    u32 *words = (u32 *)ring_framed_pool[buffer];
    for (int i = 0; i < 4; i++) number("word", words[i]);
    for (u32 i = before; i < before + 6; i++) number("byte", ring_framed_pool[buffer][i]);
}

static void ring_receiving_framed(struct ring_view *ring) {
    static struct { word base, length; } pieces[2];
    static struct { word name, name_length, pieces, count, control, control_length, flags; } header;
    static char name[200], control[64];
    int ends[2];
    call4(CALL_SOCKETPAIR, 1, 1, 0, (word)ends);
    ring_now("for frames", ring, ring_provide_of(ring_framed_pool[0], 64, 8, 0, 15), 701);
    header.name = (word)name, header.name_length = 8, header.pieces = (word)pieces, header.count = 2, header.control = (word)control, header.control_length = 12;
    struct ring_request repeated = ring_selecting(REQUEST(OP_RECVMSG, .fd = ends[0], .address = (word)&header, .priority = 2), 15);
    struct ring_request asked = repeated;
    asked.flags = 0;
    ring_now("frames without a group", ring, asked, 702);
    asked = repeated;
    asked.operation_flags = 0x100;
    ring_now("frames waiting for all", ring, asked, 703);
    ring_now("frames of two entries", ring, repeated, 704);
    header.count = 1, pieces[0].length = 20;
    call3(CALL_WRITE, (word)ends[1], (word) "abcdef", 6);
    ring_now("frames too small", ring, repeated, 705);
    // 一回目は並びの長さまで、続きはバッファの長さまで受ける。
    pieces[0].length = 40;
    ring_put(ring, &repeated);
    ring->entries[((ring_word(ring, ring->sq[O_TAIL]) - 1) & (ring->sq_entries - 1)) * 16 + 8] = 706;
    number("frames", ring_enter(ring->fd, 1, 2, RING_GETEVENTS));
    ring_drain_unflagged(ring);
    ring_framed_shown(0, 36);
    ring_framed_shown(1, 36);
    call3(CALL_WRITE, (word)ends[1], (word) "ghijklmnopqrstuvwxyz0123456789", 30);
    number("arrived", ring_enter(ring->fd, 0, 2, RING_GETEVENTS));
    ring_drain_unflagged(ring);
    ring_framed_shown(2, 36);
    ring_framed_shown(3, 36);
    ring_now("cancel frames", ring, ring_cancel_of(706, -1, 0), 707);
    // 相手が閉じれば、見出しだけを置いて終わる。
    header.name = 0, header.control_length = 0, header.count = 0;
    ring_now("frames to the end", ring, repeated, 708);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    number("closed", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    ring_drain_unflagged(ring);
    ring_framed_shown(4, 24);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    // 伝文は切り詰めを旗で知らせて続ける。
    call4(CALL_SOCKETPAIR, 1, 2, 0, (word)ends);
    repeated.fd = ends[0];
    ring_now("frames of datagrams", ring, repeated, 709);
    call3(CALL_WRITE, (word)ends[1], (word) "abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz0123456789", 60);
    number("long arrived", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    ring_drain_unflagged(ring);
    ring_framed_shown(5, 24);
    call3(CALL_WRITE, (word)ends[1], (word) "", 0);
    number("empty arrived", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
    ring_drain_unflagged(ring);
    ring_framed_shown(6, 24);
    ring_now("frames left", ring, ring_unprovide_of(100, 15), 710);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
}

static void ring_provided(void) {
    struct ring_view ring;
    ring_open_view(&ring, 8, 0);
    ring_providing(&ring);
    ring_choosing(&ring);
    ring_receiving_chosen(&ring);
    ring_linked_chosen(&ring);
    ring_receiving_repeatedly(&ring);
    ring_from_a_ring(&ring);
    ring_listing(&ring);
    ring_from_the_kernel(&ring);
    ring_receiving_framed(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}
