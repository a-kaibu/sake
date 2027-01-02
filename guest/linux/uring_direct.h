// 記述子でなく登録した表の枠に開く要求と、枠を閉じる要求の場面。process.c が uring_drain.h の後に取り込む。

enum { OP_INSTALL = 54, OP_SOCKET = 45, ALLOC_RANGE = 25, ANY_SLOT = -1, DIRECT_SLOTS = 4 };

struct ring_range { u32 offset, length; unsigned long long reserved; };

static struct ring_request ring_into(struct ring_request asked, int slot) {
    asked.file_index = slot == ANY_SLOT ? ~0u : (u32)slot + 1;
    return asked;
}

static struct ring_request ring_close_slot(int slot) { return ring_into(REQUEST(OP_CLOSE, .flags = 0), slot); }

static const char *ring_direct_path = "/dev/shm/ring_direct";

static void ring_ranged(const char *name, struct ring_view *ring, u32 offset, u32 length, u32 reserved, u32 count) {
    struct ring_range asked = {offset, length, reserved};
    number(name, ring_register(ring->fd, ALLOC_RANGE, &asked, count));
}

// 次に使われる記述子の番号。枠に開いても変わらない。
static void ring_lowest(void) {
    sword fd = opened_at("/dev/shm", 0);
    number("lowest", fd);
    call3(CALL_CLOSE, (word)fd, 0, 0);
}

static void ring_open_into(const char *name, struct ring_view *ring, int slot) {
    ring_one(name, ring, ring_into(ring_open_of(HERE, ring_direct_path, OPEN_CREATE | 2, 0666), slot));
}

static void ring_without_a_table(struct ring_view *ring) {
    ring_open_into("named slot", ring, 0);
    ring_open_into("any slot", ring, ANY_SLOT);
    ring_one("close slot", ring, ring_close_slot(0));
    ring_ranged("empty range", ring, 0, 0, 0, 0);
    ring_ranged("range", ring, 0, 1, 0, 0);
}

static void ring_open_slots(struct ring_view *ring) {
    static int slots[DIRECT_SLOTS] = {-1, -1, -1, -1};
    number("register", ring_register(ring->fd, REGISTER_FILES, slots, DIRECT_SLOTS));
    ring_lowest();
    ring_open_into("third", ring, 2);
    ring_lowest();
    ring_open_into("after it", ring, ANY_SLOT);
    ring_open_into("wraps", ring, ANY_SLOT);
    ring_open_into("and on", ring, ANY_SLOT);
    ring_open_into("full", ring, ANY_SLOT);
    ring_open_into("replaced", ring, 2);
    ring_open_into("outside", ring, DIRECT_SLOTS);
    ring_one("write", ring, ring_slot(ring_write_of("direct", 6), 2));
    ring_one("read", ring, ring_slot(ring_read_of(16), 2));
    ring_bytes("got");
    ring_one("close", ring, ring_close_slot(1));
    ring_one("closed", ring, ring_close_slot(1));
    ring_one("close outside", ring, ring_close_slot(DIRECT_SLOTS));
    struct ring_request both = ring_close_slot(0);
    both.fd = 1;
    ring_one("slot and descriptor", ring, both);
    ring_one("fixed close", ring, ring_slot(ring_close_slot(0), 0));
    ring_one("read closed", ring, ring_slot(ring_read_of(4), 1));
    ring_one("the freed one", ring, ring_into(ring_open_of(HERE, ring_direct_path, 0, 0), ANY_SLOT));
    ring_one("cloexec", ring, ring_into(ring_open_of(HERE, ring_direct_path, OPEN_CLOEXEC, 0), 0));
    ring_one("cloexec without a name", ring, ring_into(ring_open_of(HERE, "", OPEN_CLOEXEC, 0), 0));
    ring_one("missing", ring, ring_into(ring_open_of(HERE, "/dev/shm/ring_absent", 0, 0), 0));
    ring_ranged("no argument count", ring, 0, 1, 0, 1);
    ring_ranged("reserved", ring, 0, 1, 1, 0);
    ring_ranged("overflow", ring, ~0u, 2, 1, 0);
    ring_ranged("beyond", ring, 2, 3, 0, 0);
    ring_ranged("upper half", ring, 2, 2, 0, 0);
    // (範囲の外の空いた枠から探し始めたときは版で違うので、範囲の中だけを空ける)
    ring_open_into("range is full", ring, ANY_SLOT);
    ring_one("free high", ring, ring_close_slot(3));
    ring_open_into("in the range", ring, ANY_SLOT);
    ring_lowest();
    number("unregister", ring_register(ring->fd, UNREGISTER_FILES, 0, 0));
}

static void ring_accept_into(struct ring_view *ring) {
    static const char local[] = "\1\0\0ring_direct_net";
    word length = sizeof local - 1;
    static int slots[2] = {-1, -1};
    number("register", ring_register(ring->fd, REGISTER_FILES, slots, 2));
    sword server = call3(CALL_SOCKET, 1, 1, 0);
    number("bind", call3(CALL_BIND, (word)server, (word)local, length));
    number("listen", call3(CALL_LISTEN, (word)server, 8, 0));
    sword client[4];
    for (int i = 0; i < 4; i++) client[i] = call3(CALL_SOCKET, 1, 1, 0);
    struct ring_request accept = REQUEST(OP_ACCEPT, .fd = server);
    struct ring_request wrong = ring_into(accept, 0);
    wrong.operation_flags = OPEN_CLOEXEC;
    ring_one("cloexec", ring, wrong);
    number("connect", call3(CALL_CONNECT, (word)client[0], (word)local, length));
    ring_one("into a slot", ring, ring_into(accept, 1));
    number("write", call3(CALL_WRITE, (word)client[0], (word) "hi", 2));
    ring_one("read", ring, ring_slot(ring_read_of(16), 1));
    ring_bytes("got");
    // 空きを選ぶ繰り返しは、表が一杯になると終わる。
    struct ring_request every = ring_into(accept, ANY_SLOT);
    every.priority = 1;
    every.address = 0;
    ring_put(ring, &every);
    number("armed", ring_enter(ring->fd, 1, 0, 0));
    for (int i = 1; i < 3; i++) {
        number("connect", call3(CALL_CONNECT, (word)client[i], (word)local, length));
        number("waited", ring_enter(ring->fd, 0, 1, RING_GETEVENTS));
        ring_drain(ring);
    }
    number("unregister", ring_register(ring->fd, UNREGISTER_FILES, 0, 0));
    for (int i = 0; i < 4; i++) call3(CALL_CLOSE, (word)client[i], 0, 0);
    call3(CALL_CLOSE, (word)server, 0, 0);
}

static struct ring_request ring_socket_of(sword domain, u32 kind, u32 protocol) {
    return REQUEST(OP_SOCKET, .fd = domain, .offset = (int)kind, .length = protocol);
}

static void ring_socket_requests(struct ring_view *ring) {
    static int slots[2] = {-1, -1};
    ring_one("plain", ring, ring_socket_of(1, 1, 0));
    struct ring_request pointed = ring_socket_of(1, 1, 0);
    pointed.flags = ENTRY_FIXED;
    ring_one("fixed flag", ring, pointed);
    call3(CALL_CLOSE, 5, 0, 0);
    number("descriptor flags", call3(CALL_FCNTL, 4, 1, 0));
    number("status flags", call3(CALL_FCNTL, 4, 3, 0) & 07003);
    ring_one("flagged", ring, ring_socket_of(1, 2 | OPEN_CLOEXEC | OPEN_NONBLOCK, 0));
    number("descriptor flags", call3(CALL_FCNTL, 5, 1, 0));
    number("status flags", call3(CALL_FCNTL, 5, 3, 0) & 07003);
    ring_one("internet", ring, ring_socket_of(2, 1, 6));
    ring_one("unknown flag", ring, ring_socket_of(1, 1 | 0x10, 0));
    struct ring_request wrong = ring_socket_of(1, 1, 0);
    wrong.address = 1;
    ring_one("address", ring, wrong);
    wrong = ring_socket_of(1, 1, 0);
    wrong.priority = 1;
    ring_one("priority", ring, wrong);
    ring_one("no table", ring, ring_into(ring_socket_of(1, 1, 0), 0));
    number("register", ring_register(ring->fd, REGISTER_FILES, slots, 2));
    ring_one("into a slot", ring, ring_into(ring_socket_of(1, 1, 0), 1));
    ring_one("any slot", ring, ring_into(ring_socket_of(1, 1, 0), ANY_SLOT));
    ring_one("full", ring, ring_into(ring_socket_of(1, 1, 0), ANY_SLOT));
    ring_one("outside", ring, ring_into(ring_socket_of(1, 1, 0), 2));
    ring_one("cloexec", ring, ring_into(ring_socket_of(1, 1 | OPEN_CLOEXEC, 0), 0));
    ring_one("not connected", ring, ring_slot(REQUEST(OP_SEND, .address = (word)ring_buffer, .length = 1), 1));
    ring_lowest();
    struct ring_request install = ring_slot(REQUEST(OP_INSTALL, .flags = 0), 1);
    ring_one("install", ring, install);
    number("descriptor flags", call3(CALL_FCNTL, 7, 1, 0));
    install.operation_flags = 1;
    ring_one("install kept", ring, install);
    number("descriptor flags", call3(CALL_FCNTL, 8, 1, 0));
    install.operation_flags = 2;
    ring_one("install flags", ring, install);
    ring_one("install a descriptor", ring, REQUEST(OP_INSTALL, .fd = 1));
    ring_one("install nothing", ring, ring_slot(REQUEST(OP_INSTALL, .flags = 0), 5));
    struct ring_request placed = ring_slot(REQUEST(OP_INSTALL, .flags = 0), 1);
    placed.length = 1;
    ring_one("install length", ring, placed);
    call3(CALL_CLOSE, 7, 0, 0);
    call3(CALL_CLOSE, 8, 0, 0);
    number("unregister", ring_register(ring->fd, UNREGISTER_FILES, 0, 0));
    for (int fd = 4; fd < 7; fd++) call3(CALL_CLOSE, (word)fd, 0, 0);
}

static void ring_direct(void) {
    struct ring_view ring;
    ring_open_view(&ring, 8, 0);
    call3(CALL_UNLINKAT, (word)HERE, (word)ring_direct_path, 0);
    ring_without_a_table(&ring);
    ring_open_slots(&ring);
    ring_accept_into(&ring);
    ring_socket_requests(&ring);
    call3(CALL_UNLINKAT, (word)HERE, (word)ring_direct_path, 0);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}
