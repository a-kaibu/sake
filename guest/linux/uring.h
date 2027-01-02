// io_uring の輪の場面。process.c が取り込む。出力は、カーネルの版で変わらない事実だけにする
// (features は 6.8 の 14 個が全部あるかだけ、probe は NOP の欄だけ)。

enum { CALL_RING_SETUP = 425, CALL_RING_ENTER = 426, CALL_RING_REGISTER = 427 };
enum { RING_CQSIZE = 1 << 3, RING_CLAMP = 1 << 4, RING_ATTACH_WQ = 1 << 5, RING_SUBMIT_ALL = 1 << 7, RING_CQE32 = 1 << 11, RING_SINGLE_ISSUER = 1 << 12, RING_NO_SQARRAY = 1 << 16 };
enum { RING_GETEVENTS = 1, ENTRY_SKIP = 1 << 6, ENTRY_SELECT = 1 << 5, RING_ENTRIES_AT = 0x10000000 };
// `struct io_uring_params` の 32 ビットの語の位置。
enum { P_SQ = 0, P_CQ = 1, P_FLAGS = 2, P_FEATURES = 5, P_WQ = 6, P_RESV = 7, P_SQOFF = 10, P_CQOFF = 20, P_WORDS = 30 };
enum { O_HEAD = 0, O_TAIL = 1, O_MASK = 2, O_ENTRIES = 3, SQ_O_FLAGS = 4, SQ_O_DROPPED = 5, SQ_O_ARRAY = 6, CQ_O_OVERFLOW = 4, CQ_O_CQES = 5, CQ_O_FLAGS = 6 };

static u32 ring_params[P_WORDS];

static sword ring_setup(word entries, u32 *params) { return call3(CALL_RING_SETUP, entries, (word)params, 0); }
static sword ring_enter(sword fd, word submit, word wait, word flags) { return call5(CALL_RING_ENTER, (word)fd, submit, wait, flags, 0); }
static sword ring_register(sword fd, word opcode, void *arg, word count) { return call4(CALL_RING_REGISTER, (word)fd, opcode, (word)arg, count); }

static void cleared(u32 *words, int count) { for (int i = 0; i < count; i++) words[i] = 0; }

static sword ring_with(word entries, u32 flags, u32 cq) {
    cleared(ring_params, P_WORDS);
    ring_params[P_FLAGS] = flags;
    ring_params[P_CQ] = cq;
    return ring_setup(entries, ring_params);
}

static word ring_mapped(sword fd, word len, word prot, word offset) {
#ifdef __aarch64__
    return (word)call6(SYS_mmap, 0, len, prot, 1, (word)fd, offset);
#else
    word result;
    __asm__ volatile("push %%ebp\n mov %%eax, %%ebp\n mov $192, %%eax\n int $0x80\n pop %%ebp" : "=a"(result) : "0"(offset >> 12), "b"(0), "c"(len), "d"(prot), "S"(1), "D"((word)fd) : "memory");
    return result;
#endif
}

struct ring_view {
    sword fd;
    volatile u32 *rings, *entries;
    u32 sq[10], cq[10], sq_entries, cq_entries, flags;
};

static void ring_open_view(struct ring_view *ring, word entries, u32 flags) {
    ring->fd = ring_with(entries, flags, 0);
    number("ring", ring->fd >= 0);
    for (int i = 0; i < 10; i++) ring->sq[i] = ring_params[P_SQOFF + i], ring->cq[i] = ring_params[P_CQOFF + i];
    ring->sq_entries = ring_params[P_SQ], ring->cq_entries = ring_params[P_CQ], ring->flags = flags;
    word size = ring->sq[SQ_O_ARRAY] + ring->sq_entries * 4;
    word cqes = ring->cq[CQ_O_CQES] + ring->cq_entries * 32;
    if (cqes > size) size = cqes;
    ring->rings = (volatile u32 *)ring_mapped(ring->fd, size, 3, 0);
    ring->entries = (volatile u32 *)ring_mapped(ring->fd, ring->sq_entries * 64, 3, RING_ENTRIES_AT);
    number("mapped rings", (word)ring->rings < (word)-4096);
    number("mapped entries", (word)ring->entries < (word)-4096);
}

static u32 ring_word(struct ring_view *ring, u32 offset) { return ring->rings[offset / 4]; }

// 一件を次の枠に書き、番号の列に載せて末尾を進める。
static void ring_push(struct ring_view *ring, u32 opcode, u32 flags, u32 priority, u32 personality, u32 data) {
    u32 tail = ring_word(ring, ring->sq[O_TAIL]);
    u32 slot = tail & (ring->sq_entries - 1);
    volatile u32 *entry = ring->entries + slot * 16;
    for (int i = 0; i < 16; i++) entry[i] = 0;
    entry[0] = opcode | flags << 8 | priority << 16;
    entry[8] = data;
    entry[10] = personality << 16;
    if (!(ring->flags & RING_NO_SQARRAY)) ring->rings[ring->sq[SQ_O_ARRAY] / 4 + slot] = slot;
    ring->rings[ring->sq[O_TAIL] / 4] = tail + 1;
}

// 届いた完了を全部読み、頭を進める。
static void ring_drain(struct ring_view *ring) {
    u32 head = ring_word(ring, ring->cq[O_HEAD]), tail = ring_word(ring, ring->cq[O_TAIL]);
    number("completions", (sword)(tail - head));
    for (; head != tail; head++) {
        volatile u32 *done = ring->rings + ring->cq[CQ_O_CQES] / 4 + (head & (ring->cq_entries - 1)) * 4;
        number("data", done[0]);
        number("result", (sword)(int)done[2]);
        number("flags", done[3]);
    }
    ring->rings[ring->cq[O_HEAD] / 4] = head;
}

static void ring_state(struct ring_view *ring) {
    number("sq head", ring_word(ring, ring->sq[O_HEAD]));
    number("sq tail", ring_word(ring, ring->sq[O_TAIL]));
    number("sq flags", ring_word(ring, ring->sq[SQ_O_FLAGS]));
    number("dropped", ring_word(ring, ring->sq[SQ_O_DROPPED]));
    number("cq tail", ring_word(ring, ring->cq[O_TAIL]));
    number("overflow", ring_word(ring, ring->cq[CQ_O_OVERFLOW]));
}

static void ring_refusals(void) {
    number("no entries", ring_with(0, 0, 0));
    number("too many", ring_with(32769, 0, 0));
    number("no params", ring_setup(4, 0));
    cleared(ring_params, P_WORDS);
    ring_params[P_RESV + 1] = 1;
    number("reserved", ring_setup(4, ring_params));
    number("affinity alone", ring_with(4, 4, 0));
    number("unknown flag", ring_with(4, 0x80000000u, 0));
    number("defer alone", ring_with(4, 1 << 13, 0));
    number("taskrun flag alone", ring_with(4, 1 << 9, 0));
    number("cq none", ring_with(4, RING_CQSIZE, 0));
    number("cq small", ring_with(8, RING_CQSIZE, 4));
    number("cq large", ring_with(8, RING_CQSIZE, 70000));
    cleared(ring_params, P_WORDS);
    ring_params[P_FLAGS] = RING_ATTACH_WQ;
    number("attach other", ring_setup(4, ring_params));
    ring_params[P_WQ] = 1000;
    number("attach closed", ring_setup(4, ring_params));
}

static void ring_shape(const char *name, word entries, u32 flags, u32 cq) {
    sword fd = ring_with(entries, flags, cq);
    number(name, fd >= 0);
    number("sq entries", ring_params[P_SQ]);
    number("cq entries", ring_params[P_CQ]);
    number("flags", ring_params[P_FLAGS]);
    number("features", (ring_params[P_FEATURES] & 0x3fff) == 0x3fff);
    for (int i = P_SQOFF; i < P_WORDS; i++) number("offset", ring_params[i]);
    call3(CALL_CLOSE, (word)fd, 0, 0);
}

static void ring_file(void) {
    static char path[64], target[64];
    static _Alignas(8) unsigned char answer[256];
    sword fd = ring_with(4, 0, 0);
    number("descriptor flags", call3(CALL_FCNTL, (word)fd, 1, 0));
    number("status flags", call3(CALL_FCNTL, (word)fd, 3, 0));
    number("statx", call5(CALL_STATX, (word)fd, (word) "", 0x1000, 0x7ff, (word)answer));
    number("mode", *(unsigned short *)(answer + 28));
    number("mine", *(u32 *)(answer + 20) == own_user());
    number("size", *(u32 *)(answer + 40));
    descriptor_path(path, fd);
    sword got = call4(CALL_READLINKAT, (word)-100, (word)path, (word)target, sizeof target - 1);
    target[got > 0 ? got : 0] = 0;
    text(target);
    text("\n");
    number("reopen", call4(CALL_OPENAT, (word)-100, (word)path, 2, 0));
    number("read", call3(CALL_READ, (word)fd, (word)target, 8));
    number("write", call3(CALL_WRITE, (word)fd, (word)target, 8));
    number("seek", call3(CALL_LSEEK, (word)fd, 0, 1));
    number("executable", (sword)ring_mapped(fd, PAGE, 5, 0));
    call3(CALL_CLOSE, (word)fd, 0, 0);
}

static void ring_entries_run(u32 flags) {
    struct ring_view ring;
    ring_open_view(&ring, 8, flags);
    number("mask", ring_word(&ring, ring.sq[O_MASK]));
    number("entries", ring_word(&ring, ring.sq[O_ENTRIES]));
    number("cq mask", ring_word(&ring, ring.cq[O_MASK]));
    number("cq entries", ring_word(&ring, ring.cq[O_ENTRIES]));
    for (u32 i = 1; i <= 3; i++) ring_push(&ring, 0, 0, 0, 0, i);
    number("three", ring_enter(ring.fd, 3, 0, 0));
    ring_state(&ring);
    ring_drain(&ring);
    ring_push(&ring, 0, 0, 0, 0, 4);
    ring_push(&ring, 200, 0, 0, 0, 5);
    ring_push(&ring, 0, 0, 0, 0, 6);
    number("bad opcode", ring_enter(ring.fd, 8, 0, 0));
    ring_drain(&ring);
    number("rest", ring_enter(ring.fd, 8, 0, RING_GETEVENTS));
    ring_drain(&ring);
    ring_push(&ring, 0, 0x80, 0, 0, 7);
    number("bad flag", ring_enter(ring.fd, 1, 1, RING_GETEVENTS));
    ring_drain(&ring);
    ring_push(&ring, 0, ENTRY_SKIP, 0, 0, 8);
    ring_push(&ring, 0, ENTRY_SELECT, 0, 0, 9);
    number("skipped and selected", ring_enter(ring.fd, 2, 0, 0));
    ring_drain(&ring);
    ring_push(&ring, 0, 0, 1, 0, 10);
    number("priority", ring_enter(ring.fd, 1, 0, 0));
    ring_drain(&ring);
    ring_push(&ring, 0, 0, 0, 999, 11);
    number("personality", ring_enter(ring.fd, 1, 0, 0));
    ring_drain(&ring);
    if (!(flags & RING_NO_SQARRAY)) {
        u32 tail = ring_word(&ring, ring.sq[O_TAIL]);
        ring.rings[ring.sq[SQ_O_ARRAY] / 4 + (tail & 7)] = 100;
        ring.rings[ring.sq[O_TAIL] / 4] = tail + 1;
        number("bad index", ring_enter(ring.fd, 1, 0, 0));
        ring_state(&ring);
    }
    number("nothing waiting", ring_enter(ring.fd, 5, 0, 0));
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
    number("after close", ring_word(&ring, ring.cq[O_TAIL]) != 0);
    number("closed", ring_enter(ring.fd, 0, 0, 0));
    call3(CALL_MUNMAP, (word)ring.rings, PAGE, 0);
    call3(CALL_MUNMAP, (word)ring.entries, PAGE, 0);
}

static void ring_overflowing(void) {
    struct ring_view ring;
    ring_open_view(&ring, 1, 0);
    for (u32 i = 1; i <= 4; i++) {
        ring_push(&ring, 0, 0, 0, 0, i);
        number("one", ring_enter(ring.fd, 1, 0, 0));
    }
    ring_state(&ring);
    ring_drain(&ring);
    number("no flush", ring_enter(ring.fd, 0, 0, 0));
    ring_state(&ring);
    number("flush", ring_enter(ring.fd, 0, 0, RING_GETEVENTS));
    ring_state(&ring);
    ring_drain(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}

static void ring_issuers(u32 flags) {
    struct ring_view ring;
    ring_open_view(&ring, 4, flags);
    sword child = fork_process();
    if (child == 0) {
        number("child idle", ring_enter(ring.fd, 0, 0, 0));
        ring_push(&ring, 0, 0, 0, 0, 21);
        number("child submits", ring_enter(ring.fd, 1, 0, 0));
        number("child waits", ring_enter(ring.fd, 0, 0, RING_GETEVENTS));
        leave(0);
    }
    reap(child);
    ring_state(&ring);
    ring_drain(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}

static void ring_registrations(void) {
    static u32 probe[4 + 2 * 256];
    sword fd = ring_with(4, 0, 0);
    number("probe too many", ring_register(fd, 8, probe, 300));
    number("probe nowhere", ring_register(fd, 8, 0, 2));
    probe[1] = 1;
    number("probe dirty", ring_register(fd, 8, probe, 2));
    probe[1] = 0;
    number("probe", ring_register(fd, 8, probe, 2));
    number("probe listed", (probe[0] >> 8) & 0xff);
    number("probe nop", probe[5] & 0xffff);
    number("unknown register", ring_register(fd, 1000, 0, 0));
    number("register elsewhere", ring_register(0, 8, probe, 2));
    number("register closed", ring_register(1000, 8, probe, 2));
    number("enter elsewhere", ring_enter(0, 0, 0, 0));
    number("enter closed", ring_enter(1000, 0, 0, 0));
    number("enter flags", ring_enter(fd, 0, 0, 0x100));
    call3(CALL_CLOSE, (word)fd, 0, 0);
}

static void rings(void) {
    ring_refusals();
    ring_shape("plain", 1, 0, 0);
    ring_shape("rounded", 5, 0, 0);
    ring_shape("sized", 5, RING_CQSIZE, 100);
    ring_shape("clamped", 40000, RING_CLAMP, 0);
    ring_shape("unlisted", 5, RING_NO_SQARRAY, 0);
    ring_shape("wide", 5, RING_CQE32, 0);
    ring_file();
    ring_entries_run(0);
    ring_entries_run(RING_SUBMIT_ALL);
    ring_entries_run(RING_NO_SQARRAY);
    ring_overflowing();
    ring_issuers(0);
    ring_issuers(RING_SINGLE_ISSUER);
    ring_registrations();
}

enum { ENTRY_FIXED = 1, OP_READ_VECTOR = 1, OP_WRITE_VECTOR = 2, OP_SYNC = 3, OP_CLOSE = 19, OP_READ = 22, OP_WRITE = 23 };

// 要求の欄の全て。
struct ring_request {
    u32 opcode, flags, priority;
    sword fd;
    int offset, offset_high;
    word address;
    u32 length, operation_flags, buffer_index, file_index;
};

static void ring_put(struct ring_view *ring, const struct ring_request *asked) {
    u32 slot = ring_word(ring, ring->sq[O_TAIL]) & (ring->sq_entries - 1);
    ring_push(ring, asked->opcode, asked->flags, asked->priority, 0, slot);
    volatile u32 *entry = ring->entries + slot * 16;
    entry[1] = (u32)asked->fd;
    entry[2] = (u32)asked->offset;
    entry[3] = (u32)asked->offset_high;
    // 64 ビットの CPU では、番地の上の半分が次の語に入る。
    unsigned long long address = asked->address;
    entry[4] = (u32)address;
    entry[5] = (u32)(address >> 32);
    entry[6] = asked->length;
    entry[7] = asked->operation_flags;
    entry[10] = asked->buffer_index;
    entry[11] = asked->file_index;
}

// 一件を出して答えを待ち、答えだけを書く。
static void ring_one(const char *name, struct ring_view *ring, struct ring_request asked) {
    ring_put(ring, &asked);
    number(name, ring_enter(ring->fd, 1, 1, RING_GETEVENTS));
    u32 head = ring_word(ring, ring->cq[O_HEAD]), tail = ring_word(ring, ring->cq[O_TAIL]);
    number("completions", (sword)(tail - head));
    for (; head != tail; head++) number("result", (sword)(int)ring->rings[ring->cq[CQ_O_CQES] / 4 + (head & (ring->cq_entries - 1)) * 4 + 2]);
    ring->rings[ring->cq[O_HEAD] / 4] = head;
}

#define REQUEST(...) (struct ring_request){__VA_ARGS__}

static void ring_position(sword file) { number("position", call3(CALL_LSEEK, (word)file, 0, 1)); }

static char ring_buffer[64];

static void ring_bytes(const char *name) {
    text(name);
    text(" ");
    put(ring_buffer, sizeof ring_buffer);
    text("\n");
    for (word i = 0; i < sizeof ring_buffer; i++) ring_buffer[i] = 0;
}

static void ring_files(struct ring_view *ring) {
    static const char *path = "/dev/shm/ring_file";
    static word pieces[2 * 1025];
    sword file = opened_at(path, 01102);
    number("file", file >= 0);
    ring_one("write here", ring, REQUEST(OP_WRITE, .fd = file, .offset = -1, .offset_high = -1, .address = (word)"hello", .length = 5));
    ring_position(file);
    ring_one("write at", ring, REQUEST(OP_WRITE, .fd = file, .offset = 2, .address = (word)"XY", .length = 2));
    ring_position(file);
    ring_one("write here again", ring, REQUEST(OP_WRITE, .fd = file, .offset = -1, .offset_high = -1, .address = (word)"!", .length = 1));
    ring_one("read at", ring, REQUEST(OP_READ, .fd = file, .address = (word)ring_buffer, .length = 63));
    ring_bytes("got");
    ring_position(file);
    call3(CALL_LSEEK, (word)file, 1, 0);
    ring_one("read here", ring, REQUEST(OP_READ, .fd = file, .offset = -1, .offset_high = -1, .address = (word)ring_buffer, .length = 2));
    ring_bytes("got");
    ring_position(file);
    ring_one("read past the end", ring, REQUEST(OP_READ, .fd = file, .offset = 100, .address = (word)ring_buffer, .length = 2));
    ring_one("read nothing", ring, REQUEST(OP_READ, .fd = file, .address = (word)ring_buffer));
    ring_one("read negative", ring, REQUEST(OP_READ, .fd = file, .offset = -2, .offset_high = -1, .address = (word)ring_buffer, .length = 2));
    ring_one("write negative", ring, REQUEST(OP_WRITE, .fd = file, .offset = -2, .offset_high = -1, .address = (word)"a", .length = 1));
    ring_one("read to nowhere", ring, REQUEST(OP_READ, .fd = file, .address = 8, .length = 4));
    ring_one("read nothing to nowhere", ring, REQUEST(OP_READ, .fd = file, .address = 8));
    ring_one("write from nowhere", ring, REQUEST(OP_WRITE, .fd = file, .address = 8, .length = 4));
    ring_one("read closed", ring, REQUEST(OP_READ, .fd = 999, .address = (word)ring_buffer, .length = 4));
    ring_one("read registered", ring, REQUEST(OP_READ, .flags = ENTRY_FIXED, .fd = file, .address = (word)ring_buffer, .length = 4));
    ring_one("priority without class", ring, REQUEST(OP_READ, .priority = 4, .fd = file, .address = (word)ring_buffer, .length = 1));
    ring_one("unknown read flag", ring, REQUEST(OP_READ, .fd = file, .address = (word)ring_buffer, .length = 1, .operation_flags = 0x1000));
    sword only_read = opened_at(path, 0), only_write = opened_at(path, 1), path_only = opened_at(path, PATH_ONLY), appended = opened_at(path, 02001), directory = opened_at("/dev/shm", 0);
    ring_one("write read only", ring, REQUEST(OP_WRITE, .fd = only_read, .address = (word)"a", .length = 1));
    ring_one("read write only", ring, REQUEST(OP_READ, .fd = only_write, .address = (word)ring_buffer, .length = 1));
    ring_one("read path only", ring, REQUEST(OP_READ, .fd = path_only, .address = (word)ring_buffer, .length = 1));
    ring_one("read directory", ring, REQUEST(OP_READ, .fd = directory, .address = (word)ring_buffer, .length = 1));
    ring_one("append at start", ring, REQUEST(OP_WRITE, .fd = appended, .address = (word)"Z", .length = 1));
    number("size", call3(CALL_LSEEK, (word)file, 0, 2));
    call3(CALL_LSEEK, (word)file, 0, 0);
    pieces[0] = (word)ring_buffer, pieces[1] = 2, pieces[2] = (word)(ring_buffer + 10), pieces[3] = 3;
    ring_one("read vector at", ring, REQUEST(OP_READ_VECTOR, .fd = file, .address = (word)pieces, .length = 2));
    ring_bytes("got");
    ring_position(file);
    ring_one("read vector here", ring, REQUEST(OP_READ_VECTOR, .fd = file, .offset = -1, .offset_high = -1, .address = (word)pieces, .length = 2));
    ring_bytes("got");
    ring_position(file);
    ring_one("write vector at", ring, REQUEST(OP_WRITE_VECTOR, .fd = file, .offset = 4, .address = (word)pieces, .length = 2));
    ring_one("too many pieces", ring, REQUEST(OP_READ_VECTOR, .fd = file, .address = (word)pieces, .length = 1025));
    ring_one("no pieces", ring, REQUEST(OP_READ_VECTOR, .fd = file, .address = (word)pieces));
    ring_one("pieces nowhere", ring, REQUEST(OP_READ_VECTOR, .fd = file, .address = 8, .length = 1));
    ring_one("sync", ring, REQUEST(OP_SYNC, .fd = file));
    ring_one("sync data", ring, REQUEST(OP_SYNC, .fd = file, .operation_flags = 1));
    ring_one("sync range", ring, REQUEST(OP_SYNC, .fd = file, .offset = 10, .length = 100));
    ring_one("sync negative", ring, REQUEST(OP_SYNC, .fd = file, .offset = -1, .offset_high = -1));
    ring_one("sync read only", ring, REQUEST(OP_SYNC, .fd = only_read));
    ring_one("sync closed", ring, REQUEST(OP_SYNC, .fd = 999));
    ring_one("sync bad flag", ring, REQUEST(OP_SYNC, .fd = file, .operation_flags = 2));
    ring_one("sync address", ring, REQUEST(OP_SYNC, .fd = file, .address = 1));
    ring_one("close", ring, REQUEST(OP_CLOSE, .fd = only_read));
    ring_one("close again", ring, REQUEST(OP_CLOSE, .fd = only_read));
    number("really closed", call3(CALL_FCNTL, (word)only_read, 1, 0));
    ring_one("close the ring", ring, REQUEST(OP_CLOSE, .fd = ring->fd));
    ring_one("close offset", ring, REQUEST(OP_CLOSE, .fd = only_write, .offset = 1));
    ring_one("close address", ring, REQUEST(OP_CLOSE, .fd = only_write, .address = 1));
    ring_one("close length", ring, REQUEST(OP_CLOSE, .fd = only_write, .length = 1));
    ring_one("close flags", ring, REQUEST(OP_CLOSE, .fd = only_write, .operation_flags = 1));
    ring_one("close registered", ring, REQUEST(OP_CLOSE, .flags = ENTRY_FIXED, .fd = only_write));
    ring_one("close slot and descriptor", ring, REQUEST(OP_CLOSE, .fd = only_write, .file_index = 1));
    number("still open", call3(CALL_FCNTL, (word)only_write, 1, 0));
}

static void ring_streams(struct ring_view *ring) {
    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    ring_one("pipe write", ring, REQUEST(OP_WRITE, .fd = ends[1], .address = (word)"abc", .length = 3));
    ring_one("pipe write offset", ring, REQUEST(OP_WRITE, .fd = ends[1], .offset = 5, .address = (word)"de", .length = 2));
    ring_one("pipe write negative", ring, REQUEST(OP_WRITE, .fd = ends[1], .offset = -2, .offset_high = -1, .address = (word)"f", .length = 1));
    ring_one("pipe read", ring, REQUEST(OP_READ, .fd = ends[0], .offset = 7, .address = (word)ring_buffer, .length = 63));
    ring_bytes("got");
    ring_one("pipe sync", ring, REQUEST(OP_SYNC, .fd = ends[0]));
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    sword child = fork_process();
    if (child == 0) {
        ring_one("broken pipe", ring, REQUEST(OP_WRITE, .fd = ends[1], .address = (word)"a", .length = 1));
        leave(0);
    }
    reap(child);
    sword zero = opened_at("/dev/zero", 2), nothing = opened_at("/dev/null", 2);
    ring_buffer[0] = 'x';
    ring_one("zero read", ring, REQUEST(OP_READ, .fd = zero, .address = (word)ring_buffer, .length = 4));
    number("zeroed", ring_buffer[0]);
    ring_one("null write", ring, REQUEST(OP_WRITE, .fd = nothing, .address = (word)ring_buffer, .length = 4));
    ring_one("null read", ring, REQUEST(OP_READ, .fd = nothing, .address = (word)ring_buffer, .length = 4));
    ring_one("standard output", ring, REQUEST(OP_WRITE, .fd = 1, .offset = -1, .offset_high = -1, .address = (word)"printed\n", .length = 8));
}

// 欄の確かめで断られた要求の後は受け付けず、行って失敗した要求の後は続ける。
static void ring_batches(u32 flags) {
    struct ring_view ring;
    ring_open_view(&ring, 8, flags);
    struct ring_request bad = REQUEST(OP_SYNC, .fd = 1, .address = 1), closed = REQUEST(OP_READ, .fd = 999), plain = REQUEST(0);
    ring_put(&ring, &closed);
    ring_put(&ring, &bad);
    ring_put(&ring, &plain);
    number("batch", ring_enter(ring.fd, 3, 0, 0));
    ring_drain(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}

static void ring_moves(void) {
    struct ring_view ring;
    ring_open_view(&ring, 8, 0);
    ring_files(&ring);
    ring_streams(&ring);
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
    ring_batches(0);
    ring_batches(RING_SUBMIT_ALL);
}

// 輪の記述子の読みは、Linux では終わらない。
static void ring_blocks(void) {
    struct ring_view ring;
    ring_open_view(&ring, 2, 0);
    ring_one("own ring", &ring, REQUEST(OP_READ, .fd = ring.fd, .address = (word)ring_buffer, .length = 1));
}
