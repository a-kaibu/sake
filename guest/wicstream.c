/*
 * IWICStream の測定: 初期化の前と後の全ての方法の答え、置き場への読み書き、別の IStream とその一部・ファイルの上の流れ、参照の数、
 * ファイルの共有を書く。
 */
#include "wicfile.h"

IMPORT HRESULT WINAPI CreateStreamOnHGlobal(void *memory, DWORD delete_on_release, void **stream);

IMPORT void *WINAPI GlobalAlloc(UINT flags, SIZE_T size);
IMPORT void *WINAPI GlobalLock(void *memory);
IMPORT BOOL WINAPI GlobalUnlock(void *memory);
typedef unsigned short WCHAR;

static const GUID IID_STREAM = {0x0000000c, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_SEQUENTIAL = {0x0c733a30, 0x2a1c, 0x11ce, {0xad, 0xe5, 0x00, 0xaa, 0x00, 0x44, 0x77, 0x3d}};
static const GUID IID_WICSTREAM = {0x135ff860, 0x22b7, 0x4ddf, {0xb0, 0xf6, 0x21, 0x8f, 0x4f, 0x29, 0x9a, 0x43}};

static unsigned char room[96];

static void *stream(void) {
    void *made = NULL;
    CALL1(wic, NEW_STREAM, &made);
    SetLastError(MARK);
    return made;
}

static void reset(void) {
    DWORD i;
    for (i = 0; i < sizeof room; i++) {
        room[i] = (unsigned char)i;
    }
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

static void write(void *to, DWORD count) {
    static const unsigned char given[16] = {0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xab, 0xac, 0xad, 0xae, 0xaf};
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
        /* 時刻 (4 から 9 番の語) は 0 かどうかだけ。 */
        line("  type", info[1]);
        line("  size", info[2]);
        line("  size.high", info[3]);
        line("  modified", info[4] != 0 || info[5] != 0);
        line("  created", info[6] != 0 || info[7] != 0);
        line("  accessed", info[8] != 0 || info[9] != 0);
        bytes("  rest", &info[10], 32);
    }
}

static void every(const char *name, void *in) {
    void *clone = FILL, *other = stream();
    DWORD got[2] = {FILLED, FILLED}, put_words[2] = {FILLED, FILLED};
    put(name);
    put("\r\n");
    read(in, 4);
    write(in, 4);
    seek(in, 0, 0, 0);
    stat(in, 0);
    stat(in, 1);
    show("  commit", CALL1(in, STREAM_COMMIT, 0));
    show("  revert", CALL0(in, STREAM_REVERT));
    show("  lock", CALL5(in, STREAM_LOCK, 0, 0, 4, 0, 1));
    show("  unlock", CALL5(in, STREAM_UNLOCK, 0, 0, 4, 0, 1));
    show("  clone", CALL1(in, STREAM_CLONE, &clone));
    line("  out", placed(clone));
    show("  copy", CALL5(in, STREAM_COPY_TO, other, 4, 0, got, put_words));
    put_double(got);
    put(" ");
    put_double(put_words);
    put("\r\n");
    RELEASE(other);
    show("  size", CALL2(in, STREAM_SET_SIZE, 8, 0));
    SetLastError(MARK);
}

static void faces(const char *name, void *object) {
    static const struct {
        const char *name;
        const GUID *iid;
    } asked[] = {{"unknown", &IID_UNKNOWN}, {"stream", &IID_STREAM}, {"sequential", &IID_SEQUENTIAL}, {"wicstream", &IID_WICSTREAM}, {"source", &IID_SOURCE}, {"factory", &IID_WICFACTORY}};
    DWORD i;
    put(name);
    put("\r\n");
    line("  references", references(object));
    for (i = 0; i < sizeof asked / sizeof *asked; i++) {
        void *got = FILL;
        HRESULT hr = QUERY(object, asked[i].iid, &got);
        put("  ");
        put(asked[i].name);
        put("=");
        put_hex((DWORD)hr);
        put(" out=");
        put_hex(placed(got));
        put(" same=");
        put_hex(got == object);
        put("\r\n");
        if (hr == 0) {
            line("  references", references(object));
            RELEASE(got);
        }
    }
    SetLastError(MARK);
}

static void creation(void) {
    void *made = FILL, *in;
    show("create null", CALL1(wic, NEW_STREAM, NULL));
    show("create", CALL1(wic, NEW_STREAM, &made));
    line("  out", placed(made));
    faces("faces", made);
    line("  factory", references(wic));
    every("before", made);
    show("memory null 0", CALL2(made, STREAM_FROM_MEMORY, NULL, 0));
    show("memory 0", CALL2(made, STREAM_FROM_MEMORY, room, 0));
    read(made, 4);
    show("memory after 0", CALL2(made, STREAM_FROM_MEMORY, room, 8));
    RELEASE(made);
    in = stream();
    show("memory big", CALL2(in, STREAM_FROM_MEMORY, room, 0x80000000u));
    stat(in, 1);
    show("memory after big", CALL2(in, STREAM_FROM_MEMORY, room, 8));
    RELEASE(in);
    SetLastError(MARK);
}

static void memory(void) {
    void *in = stream();
    static const DWORD places[][3] = {{0, 0, 0}, {20, 0, 0}, {21, 0, 0}, {0, 1, 0}, {0xffffffffu, 0xffffffffu, 0}, {0, 0, 2}, {1, 0, 2}, {0xfffffffcu, 0xffffffffu, 2}, {3, 0, 1}, {0xfffffff0u, 0xffffffffu, 1}, {0xffffffecu, 0xffffffffu, 2}, {0xffffffebu, 0xffffffffu, 2}, {5, 0, 3}, {0x7fffffffu, 0, 0}, {0x80000000u, 0, 0}};
    DWORD i;
    reset();
    show("memory", CALL2(in, STREAM_FROM_MEMORY, room, 20));
    show("again", CALL2(in, STREAM_FROM_MEMORY, room, 8));
    read(in, 6);
    where(in);
    read(in, 0);
    read(in, 14);
    read(in, 1);
    seek(in, 16, 0, 0);
    read(in, 8);
    where(in);
    for (i = 0; i < sizeof places / sizeof *places; i++) {
        seek(in, places[i][0], places[i][1], places[i][2]);
        where(in);
    }
    show("seek without answer", CALL4(in, STREAM_SEEK, 2, 0, 0, NULL));
    where(in);
    show("read without count", CALL3(in, STREAM_READ, room + 40, 4, NULL));
    bytes("  room", room + 40, 6);
    where(in);
    write(in, 4);
    bytes("  room", room, 24);
    where(in);
    seek(in, 18, 0, 0);
    write(in, 4);
    bytes("  room", room, 24);
    where(in);
    seek(in, 20, 0, 0);
    write(in, 0);
    write(in, 1);
    seek(in, 0, 0, 0);
    show("write without count", CALL3(in, STREAM_WRITE, room + 60, 2, NULL));
    bytes("  room", room, 4);
    /* 置き場は写さず、後から変えた値が読める。 */
    room[2] = 0x77;
    read(in, 2);
    every("every", in);
    show("smaller", CALL2(in, STREAM_SET_SIZE, 4, 0));
    show("larger", CALL2(in, STREAM_SET_SIZE, 40, 0));
    show("same", CALL2(in, STREAM_SET_SIZE, 20, 0));
    show("high", CALL2(in, STREAM_SET_SIZE, 0, 1));
    stat(in, 1);
    stat(in, 2);
    show("commit 1", CALL1(in, STREAM_COMMIT, 1));
    line("release", RELEASE(in));
}

/* 流れの間の写し。 */
static void copying(void) {
    void *from = stream(), *to = stream();
    DWORD got[2] = {FILLED, FILLED}, put_words[2] = {FILLED, FILLED};
    reset();
    CALL2(from, STREAM_FROM_MEMORY, room, 12);
    CALL2(to, STREAM_FROM_MEMORY, room + 32, 10);
    SetLastError(MARK);
    show("copy 4", CALL5(from, STREAM_COPY_TO, to, 4, 0, got, put_words));
    put_double(got);
    put(" ");
    put_double(put_words);
    put("\r\n");
    where(from);
    where(to);
    show("copy past", CALL5(from, STREAM_COPY_TO, to, 40, 0, got, put_words));
    put_double(got);
    put(" ");
    put_double(put_words);
    put("\r\n");
    where(from);
    where(to);
    bytes("  room", room + 32, 12);
    RELEASE(from);
    RELEASE(to);
}

static void *global(void) {
    void *made = NULL;
    void *block = GlobalAlloc(2, 20);
    unsigned char *data = GlobalLock(block);
    DWORD i;
    for (i = 0; i < 20; i++) {
        data[i] = (unsigned char)(0x40 + i);
    }
    GlobalUnlock(block);
    CreateStreamOnHGlobal(block, 1, &made);
    SetLastError(MARK);
    return made;
}

static void over(void) {
    void *under = global(), *in = stream(), *part = stream();
    line("under references", references(under));
    seek(under, 5, 0, 0);
    show("from stream", CALL1(in, STREAM_FROM_STREAM, under));
    line("  under references", references(under));
    where(in);
    read(in, 3);
    where(under);
    seek(in, 1, 0, 0);
    where(under);
    write(in, 2);
    seek(in, 0, 0, 0);
    read(in, 4);
    seek(under, 9, 0, 0);
    read(in, 2);
    every("every over", in);
    stat(in, 1);
    show("again", CALL1(in, STREAM_FROM_STREAM, under));
    line("release", RELEASE(in));
    line("  under references", references(under));
    RELEASE(under);
    under = global();
    show("from region", CALL5(part, STREAM_FROM_REGION, under, 4, 0, 8, 0));
    line("  under references", references(under));
    where(under);
    where(part);
    read(part, 3);
    where(under);
    where(part);
    read(part, 8);
    where(part);
    seek(part, 9, 0, 0);
    seek(part, 0xfffffffeu, 0xffffffffu, 2);
    read(part, 1);
    write(part, 4);
    where(part);
    every("every region", part);
    stat(part, 1);
    RELEASE(part);
    part = stream();
    show("region past", CALL5(part, STREAM_FROM_REGION, under, 16, 0, 8, 0));
    stat(part, 1);
    read(part, 8);
    RELEASE(part);
    part = stream();
    show("region empty", CALL5(part, STREAM_FROM_REGION, under, 4, 0, 0, 0));
    stat(part, 1);
    RELEASE(part);
    line("release under", RELEASE(under));
    SetLastError(MARK);
}

static const WCHAR made_name[] = {'w', 'i', 'c', 's', 't', 'r', 'e', 'a', 'm', '.', 't', 'm', 'p', 0};
static const WCHAR missing[] = {'w', 'i', 'c', 'n', 'o', 'n', 'e', '.', 't', 'm', 'p', 0};
static const WCHAR nowhere[] = {'w', 'i', 'c', 'n', 'o', 'n', 'e', '\\', 'a', '.', 't', 'm', 'p', 0};

static void files(void) {
    void *in = stream();
    show("file missing", CALL2(in, STREAM_FROM_FILE, missing, 0x80000000u));
    show("file nowhere", CALL2(in, STREAM_FROM_FILE, nowhere, 0x80000000u));
    show("file access 0", CALL2(in, STREAM_FROM_FILE, missing, 0));
    CALL2(in, STREAM_FROM_MEMORY, room, 4);
    SetLastError(MARK);
    show("file missing after memory", CALL2(in, STREAM_FROM_FILE, missing, 0x80000000u));
    RELEASE(in);
}

/* 終わりを越える移動と、負の位置・知らない起点。 */
static void leaping(const char *name, void *in) {
    static const DWORD places[][3] = {{4, 0, 0}, {100, 0, 0}, {0xffffffffu, 0xffffffffu, 0}, {0, 1, 0}, {0x80000000u, 0, 0}, {0xffffff00u, 0xffffffffu, 1}, {1, 0, 2}, {0xffffffffu, 0xffffffffu, 2}, {2, 0, 3}, {0, 0x80000000u, 0}, {0xffffffffu, 0x7fffffffu, 1}};
    DWORD i;
    put(name);
    put("\r\n");
    for (i = 0; i < sizeof places / sizeof *places; i++) {
        seek(in, places[i][0], places[i][1], places[i][2]);
        where(in);
    }
    read(in, 3);
}

/* IWICStream の上の流れ。 */
static void nested(void) {
    void *bottom = stream(), *in = stream(), *part = stream(), *empty = stream(), *under;
    reset();
    CALL2(bottom, STREAM_FROM_MEMORY, room, 20);
    SetLastError(MARK);
    show("over empty", CALL1(in, STREAM_FROM_STREAM, empty));
    show("region of empty", CALL5(part, STREAM_FROM_REGION, empty, 0, 0, 4, 0));
    line("  empty references", references(empty));
    read(in, 1);
    RELEASE(in);
    RELEASE(part);
    RELEASE(empty);
    in = stream();
    part = stream();
    seek(bottom, 3, 0, 0);
    show("over wic", CALL1(in, STREAM_FROM_STREAM, bottom));
    line("  bottom references", references(bottom));
    show("region of wic", CALL5(part, STREAM_FROM_REGION, bottom, 5, 0, 8, 0));
    line("  bottom references", references(bottom));
    line("  release bottom", RELEASE(bottom));
    read(in, 2);
    read(part, 2);
    where(in);
    leaping("leap over", in);
    leaping("leap region", part);
    write(part, 3);
    RELEASE(part);
    RELEASE(in);
    under = global();
    in = stream();
    CALL1(in, STREAM_FROM_STREAM, under);
    SetLastError(MARK);
    leaping("leap global", in);
    RELEASE(in);
    in = stream();
    show("region at end", CALL5(in, STREAM_FROM_REGION, under, 20, 0, 4, 0));
    stat(in, 1);
    RELEASE(in);
    in = stream();
    show("region beyond", CALL5(in, STREAM_FROM_REGION, under, 24, 0, 4, 0));
    stat(in, 1);
    read(in, 2);
    RELEASE(in);
    in = stream();
    show("region high", CALL5(in, STREAM_FROM_REGION, under, 0, 1, 4, 0));
    stat(in, 1);
    RELEASE(in);
    in = stream();
    show("region huge", CALL5(in, STREAM_FROM_REGION, under, 0, 0, 0, 1));
    stat(in, 1);
    RELEASE(in);
    in = stream();
    show("region clamped", CALL5(in, STREAM_FROM_REGION, under, 16, 0, 8, 0));
    leaping("leap clamped", in);
    seek(in, 6, 0, 0);
    read(in, 4);
    seek(under, 0, 0, 2);
    show("grow under", CALL3(under, STREAM_WRITE, room, 10, NULL));
    stat(in, 1);
    seek(in, 2, 0, 0);
    read(in, 9);
    seek(in, 0, 0, 2);
    show("shrink under", CALL2(under, STREAM_SET_SIZE, 18, 0));
    stat(in, 1);
    seek(in, 1, 0, 0);
    read(in, 9);
    seek(in, 0, 0, 2);
    seek(in, 1, 0, 0);
    write(in, 9);
    where(in);
    RELEASE(in);
    line("release", RELEASE(under));
    in = stream();
    show("new read null", CALL3(in, STREAM_READ, NULL, 4, NULL));
    show("new write null", CALL3(in, STREAM_WRITE, NULL, 4, NULL));
    show("new stat null", CALL2(in, STREAM_STAT, NULL, 1));
    show("new seek 3", CALL4(in, STREAM_SEEK, 0, 0, 3, NULL));
    CALL2(in, STREAM_FROM_MEMORY, room, 8);
    show("second null", CALL2(in, STREAM_FROM_MEMORY, NULL, 8));
    show("second stream null", CALL1(in, STREAM_FROM_STREAM, NULL));
    show("second region null", CALL5(in, STREAM_FROM_REGION, NULL, 0, 0, 8, 0));
    show("second file null", CALL2(in, STREAM_FROM_FILE, NULL, 0x80000000u));
    show("second file access 0", CALL2(in, STREAM_FROM_FILE, missing, 0));
    show("read null 0", CALL3(in, STREAM_READ, NULL, 0, NULL));
    show("write null 0", CALL3(in, STREAM_WRITE, NULL, 0, NULL));
    RELEASE(in);
}

/* ファイルの上の流れが開いている間の、ほかの開き方。 */
static void sharing(const char *name) {
    static const char path[] = "wicstream.tmp";
    static const DWORD tries[][2] = {{0x80000000u, 1}, {0x80000000u, 3}, {0x40000000u, 3}, {0x40000000u, 7}, {0x80000000u, 0}};
    DWORD i;
    put(name);
    put("\r\n");
    for (i = 0; i < sizeof tries / sizeof *tries; i++) {
        HANDLE file;
        SetLastError(MARK);
        file = CreateFileA(path, tries[i][0], tries[i][1], NULL, 3, 0, NULL);
        put("  access=");
        put_hex(tries[i][0]);
        put(" share=");
        put_hex(tries[i][1]);
        put(" open=");
        put_hex(file != (HANDLE)-1);
        put(" error=");
        put_hex(GetLastError());
        put("\r\n");
        if (file != (HANDLE)-1) {
            CloseHandle(file);
        }
    }
    SetLastError(MARK);
}

static void opening(void) {
    static const DWORD shares[][2] = {{0x80000000u, 0}, {0x80000000u, 1}, {0x40000000u, 3}, {0x40000000u, 7}};
    void *in = stream(), *part;
    HANDLE file;
    DWORD i;
    file = CreateFileA("wicstream.tmp", 0x40000000u, 0, NULL, 2, 0, NULL);
    WriteFile(file, "abcdefghijkl", 12, &i, NULL);
    CloseHandle(file);
    SetLastError(MARK);
    show("reading", CALL2(in, STREAM_FROM_FILE, made_name, 0x80000000u));
    sharing("while reading");
    leaping("leap file", in);
    seek(in, 0, 0, 0);
    write(in, 1);
    show("  commit", CALL1(in, STREAM_COMMIT, 0));
    show("  size", CALL2(in, STREAM_SET_SIZE, 10, 0));
    part = stream();
    show("region of file", CALL5(part, STREAM_FROM_REGION, in, 2, 0, 3, 0));
    read(part, 9);
    where(in);
    RELEASE(in);
    sharing("under region");
    RELEASE(part);
    sharing("closed");
    for (i = 0; i < sizeof shares / sizeof *shares; i++) {
        file = CreateFileA("wicstream.tmp", shares[i][0], shares[i][1], NULL, 3, 0, NULL);
        in = stream();
        line("access", shares[i][0]);
        line("share", shares[i][1]);
        show("  reading", CALL2(in, STREAM_FROM_FILE, made_name, 0x80000000u));
        RELEASE(in);
        CloseHandle(file);
    }
    DeleteFileA("wicstream.tmp");
    in = stream();
    SetLastError(MARK);
    show("missing", CALL2(in, STREAM_FROM_FILE, made_name, 0x80000000u));
    show("after missing", CALL2(in, STREAM_FROM_MEMORY, room, 8));
    RELEASE(in);
}

/* NULL の引数 (落ちるなら、ここで終わる)。 */
static void nulls(void) {
    void *in = stream(), *made = stream(), *from = stream();
    DWORD got[2] = {FILLED, FILLED}, put_words[2] = {FILLED, FILLED};
    CALL2(in, STREAM_FROM_MEMORY, room, 20);
    CALL2(from, STREAM_FROM_MEMORY, room, 20);
    SetLastError(MARK);
    show("memory null", CALL2(made, STREAM_FROM_MEMORY, NULL, 4));
    show("stream null", CALL1(made, STREAM_FROM_STREAM, NULL));
    show("region null", CALL5(made, STREAM_FROM_REGION, NULL, 0, 0, 4, 0));
    show("file null", CALL2(made, STREAM_FROM_FILE, NULL, 0x80000000u));
    show("stat null", CALL2(in, STREAM_STAT, NULL, 1));
    show("clone null", CALL1(in, STREAM_CLONE, NULL));
    show("copy null", CALL5(from, STREAM_COPY_TO, NULL, 1, 0, got, put_words));
    show("read null", CALL3(in, STREAM_READ, NULL, 4, NULL));
    show("write null", CALL3(in, STREAM_WRITE, NULL, 1, NULL));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    creation();
    memory();
    copying();
    over();
    files();
    nested();
    opening();
    nulls();
    RELEASE(wic);
    ExitProcess(42);
}
