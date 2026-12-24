/*
 * HGLOBAL の上の流れ (CreateStreamOnHGlobal) の測定: インターフェイスと参照の数、読み書き、位置、大きさ、流れの間の写し、写した流れ、
 * Stat と、動かせるブロックの大きさ・鍵の数・解放を書く。
 */
#include "wic.h"

IMPORT HRESULT WINAPI CreateStreamOnHGlobal(void *memory, DWORD delete_on_release, void **stream);
IMPORT HRESULT WINAPI GetHGlobalFromStream(void *stream, void **memory);
IMPORT void *WINAPI GlobalAlloc(UINT flags, SIZE_T size);
IMPORT void *WINAPI GlobalReAlloc(void *memory, SIZE_T size, UINT flags);
IMPORT void *WINAPI GlobalLock(void *memory);
IMPORT BOOL WINAPI GlobalUnlock(void *memory);
IMPORT UINT WINAPI GlobalFlags(void *memory);
IMPORT SIZE_T WINAPI GlobalSize(void *memory);
IMPORT void *WINAPI GlobalFree(void *memory);

static const GUID IID_STREAM = {0x0000000c, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_SEQUENTIAL = {0x0c733a30, 0x2a1c, 0x11ce, {0xad, 0xe5, 0x00, 0xaa, 0x00, 0x44, 0x77, 0x3d}};

static const GUID IID_MARSHAL = {0x00000003, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_AGILE = {0x94ea2b94, 0xe9cc, 0x49e0, {0xc0, 0xff, 0xee, 0x64, 0xca, 0x8f, 0x5b, 0x90}};
static const GUID IID_PERSIST = {0x0000010c, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_PERSIST_STREAM = {0x00000109, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_STORAGE = {0x0000000b, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_LOCK_BYTES = {0x0000000a, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_DISPATCH = {0x00020400, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_WIC_STREAM = {0x135ff860, 0x22b7, 0x4ddf, {0xb0, 0xf6, 0x21, 0x8f, 0x4f, 0x29, 0x9a, 0x43}};

static unsigned char given[6000];

static void put_double(const DWORD *words) {
    put_hex(words[1]);
    put(":");
    put_hex(words[0]);
}

static void read(void *from, DWORD count) {
    unsigned char got[24];
    DWORD done = FILLED;
    fill(got, 0xcc, sizeof got);
    line("  count", count);
    show("  read", CALL3(from, STREAM_READ, got, count, &done));
    line("  done", done);
    bytes("  got", got, sizeof got);
}

/* 参照を一つ減らし、残りの数と最後のエラーを書く。 */
static void drop(void *object) {
    line("release", RELEASE(object));
    line("  error", GetLastError());
    SetLastError(MARK);
}

static void write(void *to, DWORD count) {
    DWORD done = FILLED;
    line("  count", count);
    show("  write", CALL3(to, STREAM_WRITE, given, count, &done));
    line("  done", done);
}

static void seek(void *in, DWORD low, DWORD high, DWORD origin) {
    DWORD at[2] = {FILLED, FILLED};
    put("  to=");
    put_hex(high);
    put(":");
    put_hex(low);
    put(" from=");
    put_hex(origin);
    put("\r\n");
    show("  seek", CALL4(in, STREAM_SEEK, low, high, origin, at));
    put("  at=");
    put_double(at);
    put("\r\n");
}

static void where(void *in) {
    seek(in, 0, 0, 1);
}

static void stat(void *in, DWORD flag) {
    DWORD info[18];
    fill(info, 0xcc, sizeof info);
    line("  flag", flag);
    if (show("  stat", CALL2(in, STREAM_STAT, info, flag)) == 0) {
        line("  name", placed((void *)info[0]));
        bytes("  info", &info[1], 68);
    }
}

/* 流れの動かせるブロックの大きさ・印・中身。 */
static void *block(void *in, DWORD from, DWORD count) {
    void *memory = FILL;
    const unsigned char *data;
    show("  block", GetHGlobalFromStream(in, &memory));
    line("  size", GlobalSize(memory));
    line("  flags", GlobalFlags(memory));
    data = GlobalLock(memory);
    line("  fixed", data == memory);
    bytes("  data", data + from, count);
    GlobalUnlock(memory);
    SetLastError(MARK);
    return memory;
}

static void *filled(DWORD size) {
    void *memory = GlobalAlloc(2, size);
    unsigned char *data = GlobalLock(memory);
    DWORD i;
    for (i = 0; i < size; i++) {
        data[i] = (unsigned char)(0x40 + i);
    }
    GlobalUnlock(memory);
    SetLastError(MARK);
    return memory;
}

static void *over(void *memory, DWORD own) {
    void *made = FILL;
    show("create", CreateStreamOnHGlobal(memory, own, &made));
    line("  out", placed(made));
    SetLastError(MARK);
    return made;
}

static void faces(void *object) {
    static const struct {
        const char *name;
        const GUID *iid;
    } asked[] = {{"unknown", &IID_UNKNOWN}, {"stream", &IID_STREAM}, {"sequential", &IID_SEQUENTIAL}, {"factory", &IID_WICFACTORY}, {"source", &IID_SOURCE},
                 {"marshal", &IID_MARSHAL}, {"agile", &IID_AGILE}, {"persist", &IID_PERSIST}, {"persist stream", &IID_PERSIST_STREAM},
                 {"storage", &IID_STORAGE}, {"lock bytes", &IID_LOCK_BYTES}, {"dispatch", &IID_DISPATCH}, {"wic stream", &IID_WIC_STREAM}};
    DWORD i;
    line("  add", ADDREF(object));
    line("  release", RELEASE(object));
    for (i = 0; i < sizeof asked / sizeof *asked; i++) {
        void *got = FILL;
        put("  ");
        put(asked[i].name);
        put("\r\n");
        show("  query", QUERY(object, asked[i].iid, &got));
        line("  out", placed(got));
        line("  same", got == object);
        if (placed(got) == 1) {
            line("  release", RELEASE(got));
        }
    }
    show("  query null", QUERY(object, &IID_UNKNOWN, NULL));
    SetLastError(MARK);
}

static void creation(void) {
    void *memory, *in, *got = FILL;
    show("create null out", CreateStreamOnHGlobal(NULL, 1, NULL));
    in = over(NULL, 1);
    faces(in);
    block(in, 0, 0);
    read(in, 4);
    stat(in, 0);
    stat(in, 1);
    drop(in);
    memory = filled(20);
    in = over(memory, 0);
    stat(in, 1);
    read(in, 24);
    line("same block", block(in, 0, 20) == memory);
    drop(in);
    line("  size", GlobalSize(memory));
    in = over(memory, 1);
    drop(in);
    memory = GlobalAlloc(0, 12);
    fill(memory, 0x11, 12);
    in = over(memory, 0);
    if (placed(in) == 1) {
        read(in, 13);
        write(in, 4);
        got = block(in, 0, 16);
        memory = got;
        write(in, 3000);
        got = block(in, 0, 16);
        drop(in);
        memory = got;
    }
    line("  size", GlobalSize(memory));
    GlobalFree(memory);
    got = FILL;
    show("block null", GetHGlobalFromStream(NULL, &got));
    line("  out", placed(got));
}

/* 書いて大きくした後も、動かせるブロックの手は同じか。 */
static void handles(void) {
    void *memory = filled(20), *in = over(memory, 1);
    seek(in, 20, 0, 0);
    write(in, 6000);
    line("same block", block(in, 0, 24) == memory);
    show("  set", CALL2(in, STREAM_SET_SIZE, 7, 0));
    line("same block", block(in, 0, 7) == memory);
    line("locked", GlobalLock(memory) != NULL);
    seek(in, 0, 0, 0);
    write(in, 40);
    line("same block", block(in, 0, 8) == memory);
    show("  set", CALL2(in, STREAM_SET_SIZE, 0, 0));
    line("same block", block(in, 0, 1) == memory);
    drop(in);
}

/* 大きくなる書き方ごとの、動かせるブロックの大きさ。 */
static void growth(void) {
    static const DWORD counts[] = {1, 4, 0, 7, 20, 100, 400, 1, 3000, 5000, 6000, 3};
    void *in = over(NULL, 1);
    DWORD i;
    for (i = 0; i < sizeof counts / sizeof *counts; i++) {
        write(in, counts[i]);
        block(in, 0, 0);
        stat(in, 1);
    }
    RELEASE(in);
}

static void places(void) {
    static const DWORD asked[][3] = {{0, 0, 0}, {20, 0, 0}, {21, 0, 0}, {0, 1, 0}, {0xffffffffu, 0xffffffffu, 0}, {0, 0, 2}, {1, 0, 2}, {0xfffffffcu, 0xffffffffu, 2}, {3, 0, 1}, {0xfffffff0u, 0xffffffffu, 1}, {0xffffffecu, 0xffffffffu, 2}, {0xffffffebu, 0xffffffffu, 2}, {5, 0, 3}, {0x7fffffffu, 0, 0}, {0x80000000u, 0, 0}, {0xffffffffu, 0, 0}, {1, 0, 1}, {1, 1, 1}};
    void *in = over(filled(20), 1);
    DWORD i;
    for (i = 0; i < sizeof asked / sizeof *asked; i++) {
        seek(in, asked[i][0], asked[i][1], asked[i][2]);
        where(in);
        read(in, 2);
    }
    show("seek without answer", CALL4(in, STREAM_SEEK, 2, 0, 0, NULL));
    where(in);
    show("read without count", CALL3(in, STREAM_READ, given + 40, 4, NULL));
    bytes("  room", given + 40, 6);
    where(in);
    read(in, 0);
    show("read null 0", CALL3(in, STREAM_READ, NULL, 0, NULL));
    where(in);
    seek(in, 0x7fffffffu, 0, 1);
    seek(in, 0x7fffffffu, 0, 1);
    seek(in, 0x7fffffffu, 0, 1);
    seek(in, 0x80000000u, 0xffffffffu, 1);
    seek(in, 0x80000000u, 0, 2);
    seek(in, 0x7fffffffu, 0, 2);
    read(in, 0);
    /* 終わりより後ろへ書くと、間に何が入るか。 */
    seek(in, 18, 0, 0);
    write(in, 4);
    block(in, 0, 22);
    seek(in, 30, 0, 0);
    write(in, 0);
    block(in, 0, 0);
    stat(in, 1);
    write(in, 2);
    block(in, 0, 22);
    block(in, 22, 10);
    stat(in, 1);
    show("write without count", CALL3(in, STREAM_WRITE, given, 2, NULL));
    where(in);
    RELEASE(in);
}

static void sizes(void) {
    static const DWORD asked[][2] = {{8, 0}, {8, 0}, {30, 0}, {0, 0}, {5, 0}, {0, 1}, {4, 1}, {1000, 0}};
    void *in = over(filled(20), 1);
    DWORD i;
    seek(in, 12, 0, 0);
    for (i = 0; i < sizeof asked / sizeof *asked; i++) {
        put("size ");
        put_hex(asked[i][1]);
        put(":");
        put_hex(asked[i][0]);
        put("\r\n");
        show("  set", CALL2(in, STREAM_SET_SIZE, asked[i][0], asked[i][1]));
        block(in, 0, asked[i][0] < 8 ? asked[i][0] : 8);
        stat(in, 1);
        where(in);
        read(in, 3);
    }
    RELEASE(in);
    /* 流れの外で大きさを変えたブロック。 */
    in = over(filled(20), 1);
    line("moved", GlobalReAlloc(block(in, 0, 0), 28, 2) != NULL);
    stat(in, 1);
    seek(in, 18, 0, 0);
    read(in, 6);
    seek(in, 0, 0, 2);
    write(in, 2);
    block(in, 0, 24);
    stat(in, 1);
    RELEASE(in);
}

static void copy(const char *name, void *from, void *to, DWORD low, DWORD high) {
    DWORD got[2] = {FILLED, FILLED}, put_words[2] = {FILLED, FILLED};
    show(name, CALL5(from, STREAM_COPY_TO, to, low, high, got, put_words));
    put("  ");
    put_double(got);
    put(" ");
    put_double(put_words);
    put("\r\n");
    where(from);
    where(to);
}

static void copying(void) {
    void *from = over(filled(20), 1), *to = over(filled(4), 1), *twin = FILL, *third = FILL;
    seek(from, 3, 0, 0);
    copy("copy 5", from, to, 5, 0);
    block(to, 0, 5);
    copy("copy 100", from, to, 100, 0);
    block(to, 0, 17);
    copy("copy end", from, to, 1, 0);
    seek(from, 2, 0, 0);
    copy("copy high", from, to, 0, 1);
    seek(from, 4, 0, 0);
    copy("copy self", from, from, 6, 0);
    block(from, 0, 20);
    seek(from, 40, 0, 0);
    copy("copy past", from, to, 6, 0);
    write(from, 0);
    stat(from, 1);
    seek(from, 40, 0, 0);
    copy("copy at end", from, to, 0, 0);
    seek(from, 5, 0, 0);
    copy("copy 0", from, to, 0, 0);
    copy("copy most", from, to, 0xffffffffu, 0xffffffffu);
    stat(to, 1);
    seek(from, 1, 0, 0);
    show("copy without counts", CALL5(from, STREAM_COPY_TO, to, 2, 0, NULL, NULL));
    where(from);
    /* 写した流れ。 */
    seek(from, 7, 0, 0);
    show("clone", CALL1(from, STREAM_CLONE, &twin));
    line("  out", placed(twin));
    line("  same", twin == from);
    where(twin);
    read(twin, 2);
    where(from);
    line("same block", block(twin, 0, 0) == block(from, 0, 0));
    seek(twin, 0, 0, 0);
    write(twin, 25);
    stat(from, 1);
    seek(twin, 23, 0, 0);
    seek(from, 1, 0, 0);
    copy("copy twin", from, twin, 9, 0);
    block(from, 0, 32);
    line("  add", ADDREF(twin));
    line("  release", RELEASE(twin));
    show("clone", CALL1(twin, STREAM_CLONE, &third));
    where(third);
    drop(from);
    read(third, 3);
    stat(twin, 1);
    drop(twin);
    block(third, 0, 4);
    drop(third);
    RELEASE(to);
}

static void others(void) {
    void *in = over(filled(20), 1);
    static const DWORD flags[] = {0, 1, 2, 3, 4, 8, 0xffffffffu};
    DWORD i;
    for (i = 0; i < sizeof flags / sizeof *flags; i++) {
        line("commit flag", flags[i]);
        show("  commit", CALL1(in, STREAM_COMMIT, flags[i]));
        stat(in, flags[i]);
    }
    show("revert", CALL0(in, STREAM_REVERT));
    show("lock", CALL5(in, STREAM_LOCK, 0, 0, 4, 0, 1));
    show("unlock", CALL5(in, STREAM_UNLOCK, 0, 0, 4, 0, 1));
    show("lock 0", CALL5(in, STREAM_LOCK, 0, 0, 0, 0, 0));
    show("clone null", CALL1(in, STREAM_CLONE, NULL));
    show("stat null", CALL2(in, STREAM_STAT, NULL, 1));
    show("block null out", GetHGlobalFromStream(in, NULL));
    show("read null 0", CALL3(in, STREAM_READ, NULL, 0, NULL));
    show("write null 0", CALL3(in, STREAM_WRITE, NULL, 0, NULL));
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof given; i++) {
        given[i] = (unsigned char)(0xa0 + i);
    }
    SetLastError(MARK);
    creation();
    handles();
    growth();
    places();
    sizes();
    copying();
    others();
    ExitProcess(42);
}
