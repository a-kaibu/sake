// io_uring のファイルの登録と、枠の番号を指す要求の場面。process.c が uring_events.h の後に取り込む。

enum { REGISTER_FILES = 2, UNREGISTER_FILES = 3, UPDATE_FILES = 6, SLOT_SKIPPED = -2, MORE_THAN_ANY_TABLE = (1 << 20) + 1 };

// `struct io_uring_files_update`。
struct ring_replacement { u32 offset, reserved; unsigned long long files; };

static void ring_update_of(const char *name, struct ring_view *ring, u32 offset, int *files, u32 count) {
    struct ring_replacement asked = {offset, 0, (word)files};
    number(name, ring_register(ring->fd, UPDATE_FILES, &asked, count));
}

// 枠 `slot` を指す要求。
static struct ring_request ring_slot(struct ring_request asked, int slot) {
    asked.flags |= ENTRY_FIXED;
    asked.fd = slot;
    return asked;
}

static struct ring_request ring_read_of(u32 length) { return REQUEST(OP_READ, .address = (word)ring_buffer, .length = length); }
static struct ring_request ring_write_of(const char *bytes, u32 length) { return REQUEST(OP_WRITE, .offset = -1, .offset_high = -1, .address = (word)bytes, .length = length); }

static void ring_register_refusals(struct ring_view *ring) {
    int files[2] = {0, 999};
    number("no table to update", ring_register(ring->fd, UNREGISTER_FILES, 0, 0));
    ring_update_of("update without a table", ring, 0, files, 1);
    number("nowhere", ring_register(ring->fd, REGISTER_FILES, 0, 1));
    number("none", ring_register(ring->fd, REGISTER_FILES, files, 0));
    number("too many", ring_register(ring->fd, REGISTER_FILES, files, MORE_THAN_ANY_TABLE));
    number("unreadable", ring_register(ring->fd, REGISTER_FILES, (void *)16, 1));
    number("closed descriptor", ring_register(ring->fd, REGISTER_FILES, files, 2));
    int own = (int)ring->fd;
    number("itself", ring_register(ring->fd, REGISTER_FILES, &own, 1));
    ring_now("fixed without a table", ring, ring_slot(ring_read_of(1), 0), 1);
}

static void ring_update_refusals(struct ring_view *ring, int *files) {
    number("update none", ring_register(ring->fd, UPDATE_FILES, files, 0));
    number("update nowhere", ring_register(ring->fd, UPDATE_FILES, 0, 1));
    struct ring_replacement asked = {0, 1, (word)files};
    number("update reserved", ring_register(ring->fd, UPDATE_FILES, &asked, 1));
    ring_update_of("update wraps", ring, 0xffffffffu, files, 2);
    ring_update_of("update outside", ring, 3, files, 2);
    ring_update_of("update unreadable", ring, 0, (int *)16, 1);
}

static void ring_registered_file(struct ring_view *ring) {
    const char *path = "/dev/shm/ring_registered";
    int ends[2], pair[2];
    ring_pipe(ends);
    sword file = opened_at(path, 01102);
    int files[4] = {(int)file, -1, ends[0], ends[1]};
    number("register", ring_register(ring->fd, REGISTER_FILES, files, 4));
    number("register again", ring_register(ring->fd, REGISTER_FILES, files, 4));
    call3(CALL_CLOSE, (word)file, 0, 0);
    // 記述子を閉じても、枠は開いたものを持つ。
    ring_one("write", ring, ring_slot(ring_write_of("registered", 10), 0));
    ring_one("read", ring, ring_slot(ring_read_of(6), 0));
    ring_bytes("got");
    ring_now("empty slot", ring, ring_slot(ring_read_of(1), 1), 4);
    ring_now("outside", ring, ring_slot(ring_read_of(1), 4), 5);
    ring_now("negative", ring, ring_slot(ring_read_of(1), -1), 6);
    ring_now("close a slot", ring, ring_slot(REQUEST(OP_CLOSE, .flags = 0), 2), 7);
    ring_now("poll", ring, ring_slot(ring_poll_of(0, WAIT_IN), 2), 8);
    ring_now("write the pipe", ring, ring_slot(ring_write_of("through", 7), 3), 9);
    ring_drain(ring);
    ring_now("read the pipe", ring, ring_slot(ring_read_of(7), 2), 10);
    ring_bytes("got");
    // 取り消しは、枠でも記述子でも同じ開いたものを指す。
    ring_now("poll a slot", ring, ring_slot(ring_poll_of(0, WAIT_IN), 2), 20);
    ring_now("cancel an empty slot", ring, ring_cancel_of(0, 1, CANCEL_FD | CANCEL_FIXED), 21);
    ring_now("cancel by slot", ring, ring_cancel_of(0, 2, CANCEL_FD | CANCEL_FIXED), 22);
    ring_now("poll a slot again", ring, ring_slot(ring_poll_of(0, WAIT_IN), 2), 23);
    ring_now("cancel by descriptor", ring, ring_cancel_of(0, ends[0], CANCEL_FD), 24);
    ring_now("poll directly", ring, ring_poll_of(ends[0], WAIT_IN), 25);
    ring_now("cancel by marked slot", ring, ring_slot(ring_cancel_of(0, 0, CANCEL_FD), 2), 26);
    // 待つ読みは、枠を空にしても終わる。
    ring_now("read waits", ring, ring_slot(ring_read_of(5), 2), 11);
    ring_update_refusals(ring, files);
    int cleared_slot[1] = {-1};
    ring_update_of("clear the reader", ring, 2, cleared_slot, 1);
    call3(CALL_WRITE, (word)ends[1], (word) "later", 5);
    ring_drain(ring);
    ring_bytes("got");
    ring_pair(pair, 1);
    int next[4] = {SLOT_SKIPPED, pair[0], pair[1], -1};
    ring_update_of("replace", ring, 0, next, 4);
    ring_one("skipped slot", ring, ring_slot(ring_read_of(4), 0));
    ring_bytes("got");
    ring_now("send", ring, ring_slot(ring_send_of(0, "over", 4), 1), 13);
    ring_now("receive", ring, ring_slot(ring_recv_of(0, 4, 0), 2), 14);
    ring_bytes("got");
    int partly[2] = {pair[0], 999};
    ring_update_of("partly", ring, 0, partly, 2);
    ring_now("cleared by the failure", ring, ring_slot(ring_read_of(1), 1), 15);
    int none[1] = {999};
    ring_update_of("nothing done", ring, 2, none, 1);
    ring_now("also cleared", ring, ring_slot(ring_read_of(1), 2), 16);
    number("unregister with argument", ring_register(ring->fd, UNREGISTER_FILES, files, 0));
    number("unregister with count", ring_register(ring->fd, UNREGISTER_FILES, 0, 1));
    number("unregister", ring_register(ring->fd, UNREGISTER_FILES, 0, 0));
    number("unregister again", ring_register(ring->fd, UNREGISTER_FILES, 0, 0));
    ring_now("after", ring, ring_slot(ring_read_of(1), 0), 17);
    number("register anew", ring_register(ring->fd, REGISTER_FILES, pair, 2));
    for (int i = 0; i < 2; i++) call3(CALL_CLOSE, (word)ends[i], 0, 0), call3(CALL_CLOSE, (word)pair[i], 0, 0);
}

static void ring_registered_files(void) {
    struct ring_view ring;
    ring_open_view(&ring, 8, 0);
    ring_register_refusals(&ring);
    ring_registered_file(&ring);
    // 登録の表を持ったまま輪を閉じる。
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}
