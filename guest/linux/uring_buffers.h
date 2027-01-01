// io_uring のバッファの登録と、固定の読み書きの場面。process.c が memlimit.h の後に取り込む。

enum { REGISTER_BUFFERS = 0, UNREGISTER_BUFFERS = 1, OP_READ_FIXED = 4, OP_WRITE_FIXED = 5, REMAP_FIXED = 2 };

struct ring_vector { word base, length; };

static struct ring_request ring_fixed_read(sword fd, word address, u32 length, u32 index) {
    return REQUEST(OP_READ_FIXED, .fd = fd, .address = address, .length = length, .buffer_index = index);
}

static struct ring_request ring_fixed_write(sword fd, word address, u32 length, u32 index) {
    return REQUEST(OP_WRITE_FIXED, .fd = fd, .address = address, .length = length, .buffer_index = index);
}

static struct ring_request ring_file_read(sword fd) { return REQUEST(OP_READ, .fd = fd, .address = (word)ring_buffer, .length = 20); }

static word ring_page(word at, u32 flags) { return (word)anonymous(at, PAGE, 3, 2 | flags); }

// 番地 `at` の `length` バイトを書く。
static void ring_seen(const char *name, word at, word length) {
    text(name);
    text(" ");
    put((const char *)at, length);
    text("\n");
}

static void ring_store(word at, const char *bytes) {
    for (char *to = (char *)at; *bytes; bytes++, to++) *to = *bytes;
}

static void ring_buffer_refusals(struct ring_view *ring) {
    word page = ring_page(0, 0), sealed = (word)anonymous(0, PAGE, 1, 2);
    struct ring_vector one = {page, PAGE}, asked;
    number("none to remove", ring_register(ring->fd, UNREGISTER_BUFFERS, 0, 0));
    ring_one("fixed without a table", ring, ring_fixed_read(0, page, 1, 0));
    number("nowhere", ring_register(ring->fd, REGISTER_BUFFERS, 0, 1));
    number("none", ring_register(ring->fd, REGISTER_BUFFERS, &one, 0));
    number("too many", ring_register(ring->fd, REGISTER_BUFFERS, &one, 16385));
    number("unreadable", ring_register(ring->fd, REGISTER_BUFFERS, (void *)16, 1));
    asked = (struct ring_vector){0, PAGE};
    number("length without address", ring_register(ring->fd, REGISTER_BUFFERS, &asked, 1));
    asked = (struct ring_vector){page, 0};
    number("address without length", ring_register(ring->fd, REGISTER_BUFFERS, &asked, 1));
    asked = (struct ring_vector){sealed, PAGE};
    number("read only", ring_register(ring->fd, REGISTER_BUFFERS, &asked, 1));
    call3(CALL_MUNMAP, sealed, PAGE, 0);
    number("unmapped", ring_register(ring->fd, REGISTER_BUFFERS, &asked, 1));
    call3(CALL_MUNMAP, page, PAGE, 0);
}

static void ring_buffer_transfers(struct ring_view *ring) {
    word page = ring_page(0, 0);
    struct ring_vector table[3] = {{page, 100}, {0, 0}, {page + 200, 100}};
    number("register", ring_register(ring->fd, REGISTER_BUFFERS, table, 3));
    number("register again", ring_register(ring->fd, REGISTER_BUFFERS, table, 3));
    sword file = opened_at("/dev/shm/ring_fixed", 01102);
    ring_store(page, "fixed bytes");
    ring_one("write", ring, ring_fixed_write(file, page, 11, 0));
    ring_one("read into the middle", ring, ring_fixed_read(file, page + 20, 5, 0));
    ring_seen("got", page + 20, 5);
    ring_one("read past the buffer", ring, ring_fixed_read(file, page + 90, 20, 0));
    ring_one("read before the buffer", ring, ring_fixed_read(file, page + 199, 4, 2));
    ring_one("empty slot", ring, ring_fixed_read(file, page, 1, 1));
    ring_one("outside the table", ring, ring_fixed_read(file, page, 1, 3));
    ring_one("closed descriptor", ring, ring_fixed_read(999, page, 1000, 0));
    ring_one("third buffer", ring, ring_fixed_read(file, page + 200, 11, 2));
    ring_seen("got", page + 200, 11);
    int ends[2];
    ring_pipe(ends);
    ring_one("read the write end", ring, ring_fixed_read(ends[1], page, 1, 0));
    ring_now("read waits", ring, ring_fixed_read(ends[0], page + 40, 8, 0), 1);
    call3(CALL_WRITE, (word)ends[1], (word) "arrived", 7);
    ring_drain(ring);
    ring_seen("got", page + 40, 7);
    // 登録を解いても、待っている読みはバッファに届く。
    ring_now("read waits again", ring, ring_fixed_read(ends[0], page + 60, 8, 0), 2);
    number("unregister with argument", ring_register(ring->fd, UNREGISTER_BUFFERS, table, 0));
    number("unregister", ring_register(ring->fd, UNREGISTER_BUFFERS, 0, 0));
    number("unregister again", ring_register(ring->fd, UNREGISTER_BUFFERS, 0, 0));
    call3(CALL_WRITE, (word)ends[1], (word) "later", 5);
    ring_drain(ring);
    ring_seen("got", page + 60, 5);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    call3(CALL_CLOSE, (word)file, 0, 0);
    call3(CALL_MUNMAP, page, PAGE, 0);
}

// 固定したページは、番地を外しても、捨てても、移しても、同じページのまま。
static void ring_buffer_pages(struct ring_view *ring) {
    word page = ring_page(0, 0), away = ring_page(0, 0);
    struct ring_vector one = {page, PAGE};
    ring_store(page, "pinned");
    number("register", ring_register(ring->fd, REGISTER_BUFFERS, &one, 1));
    sword file = opened_at("/dev/shm/ring_pinned", 01102);
    number("discard", call3(CALL_MADVISE, page, PAGE, DISCARD));
    ring_seen("after discard", page, 6);
    ring_one("write the pinned page", ring, ring_fixed_write(file, page, 6, 0));
    call3(CALL_MUNMAP, page, PAGE, 0);
    ring_one("write after unmap", ring, ring_fixed_write(file, page + 1, 5, 0));
    ring_page(page, 0x10);
    ring_one("read into the old page", ring, ring_fixed_read(file, page, 6, 0));
    ring_seen("the new page", page, 6);
    number("unregister", ring_register(ring->fd, UNREGISTER_BUFFERS, 0, 0));
    ring_one("read the file", ring, ring_file_read(file));
    ring_bytes("file");
    ring_store(page, "moving");
    number("register", ring_register(ring->fd, REGISTER_BUFFERS, &one, 1));
    word moved = (word)six(CALL_REMAP, page, PAGE, PAGE, MAY_MOVE_MAPPING | REMAP_FIXED, away, 0);
    number("moved", moved == away);
    ring_one("write from the old address", ring, ring_fixed_write(file, page, 6, 0));
    ring_one("read to the old address", ring, ring_fixed_read(file, page + 100, 6, 0));
    ring_seen("seen at the new address", away + 100, 6);
    number("unregister", ring_register(ring->fd, UNREGISTER_BUFFERS, 0, 0));
    ring_one("read the file", ring, ring_file_read(file));
    ring_bytes("file");
    // 登録したまま輪を閉じる。
    number("register", ring_register(ring->fd, REGISTER_BUFFERS, &(struct ring_vector){away, PAGE}, 1));
    call3(CALL_CLOSE, (word)file, 0, 0);
}

static void ring_registered_buffers(void) {
    struct ring_view ring;
    ring_open_view(&ring, 8, 0);
    ring_buffer_refusals(&ring);
    ring_buffer_transfers(&ring);
    ring_buffer_pages(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}
