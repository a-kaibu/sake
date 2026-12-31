/*
 * shlwapi の SHCreateMemStream の作る流れの、IStream の全ての関数を問うゲスト。答えの HRESULT・書いた数・最後のエラー・位置と長さを書く。
 */
#include "out.h"
#include "user.h"

typedef unsigned char BYTE;
typedef void ***STREAM;
typedef unsigned long long ULARGE;
typedef DWORD GUID_[4];

IMPORT STREAM WINAPI SHCreateMemStream(const BYTE *data, UINT size);

/* IStream の表の番号 */
enum { QUERY, ADDREF, RELEASE, READ, WRITE, SEEK, SETSIZE, COPYTO, COMMIT, REVERT, LOCK, UNLOCK, STAT, CLONE };
#define SLOT(stream, at, type) ((type)(*(stream))[at])
/* 下の語と上の語の 64 ビットの数 */
#define LARGE(low, high) ((ULARGE)(low) | (ULARGE)(high) << 32)
#ifdef _WIN64
#define STATSTG_WORDS 20
#else
#define STATSTG_WORDS 18
#endif

typedef DWORD(WINAPI *Unary)(STREAM);
typedef DWORD(WINAPI *Query)(STREAM, const DWORD *, STREAM *);
typedef DWORD(WINAPI *Move)(STREAM, void *, DWORD, DWORD *);
typedef DWORD(WINAPI *Seek)(STREAM, ULARGE, DWORD, DWORD *);
typedef DWORD(WINAPI *Size)(STREAM, ULARGE);
typedef DWORD(WINAPI *Copy)(STREAM, STREAM, ULARGE, DWORD *, DWORD *);
typedef DWORD(WINAPI *Flags)(STREAM, DWORD);
typedef DWORD(WINAPI *Region)(STREAM, ULARGE, ULARGE, DWORD);
typedef DWORD(WINAPI *Stat)(STREAM, DWORD *, DWORD);
typedef DWORD(WINAPI *Clone)(STREAM, STREAM *);

static BYTE buffer[4200];
static BYTE pattern[4200];

static void name(const char *what) {
    put(what);
    SetLastError(1234);
}

static void answer(DWORD result) {
    DWORD error = GetLastError();
    put(" ");
    put_hex(result);
    put(" error=");
    put_hex(error);
}

static void value(const char *what, DWORD number) {
    put(" ");
    put(what);
    put("=");
    put_hex(number);
}

static void end(void) {
    put("\r\n");
}

static void bytes(const BYTE *from, DWORD count) {
    char pair[3] = {0, 0, 0};
    DWORD i;
    put(" [");
    for (i = 0; i < count && i < 24; i++) {
        pair[0] = "0123456789abcdef"[from[i] >> 4];
        pair[1] = "0123456789abcdef"[from[i] & 15];
        put(pair);
    }
    put("]");
}

static void seek(STREAM s, DWORD low, DWORD high, DWORD origin) {
    DWORD at[2] = {0xaaaaaaaa, 0xbbbbbbbb};
    name("seek");
    value("by", low);
    value("high", high);
    value("from", origin);
    SetLastError(1234);
    answer(SLOT(s, SEEK, Seek)(s, LARGE(low, high), origin, at));
    value("at", at[0]);
    value("above", at[1]);
    end();
}

static void read(STREAM s, DWORD count) {
    DWORD got = 0xcccccccc;
    int i;
    for (i = 0; i < 4200; i++) {
        buffer[i] = 0xee;
    }
    name("read");
    value("count", count);
    SetLastError(1234);
    answer(SLOT(s, READ, Move)(s, buffer, count, &got));
    value("got", got);
    bytes(buffer, count + 2);
    end();
}

static void write(STREAM s, DWORD count) {
    DWORD done = 0xcccccccc;
    name("write");
    value("count", count);
    SetLastError(1234);
    answer(SLOT(s, WRITE, Move)(s, pattern, count, &done));
    value("done", done);
    end();
}

static void set_size(STREAM s, DWORD low, DWORD high) {
    name("setsize");
    value("low", low);
    value("high", high);
    SetLastError(1234);
    answer(SLOT(s, SETSIZE, Size)(s, LARGE(low, high)));
    end();
}

static void stat(STREAM s, DWORD flags) {
    DWORD words[STATSTG_WORDS];
    int i;
    for (i = 0; i < STATSTG_WORDS; i++) {
        words[i] = 0xdddddddd;
    }
    name("stat");
    value("flags", flags);
    SetLastError(1234);
    answer(SLOT(s, STAT, Stat)(s, words, flags));
    for (i = 0; i < STATSTG_WORDS; i++) {
        put(i == 0 ? " " : ",");
        put_hex(words[i]);
    }
    end();
}

/* 今の位置と長さと中身の初め (位置は元へ戻す) */
static void show(STREAM s) {
    DWORD at[2], size[2], got = 0;
    SLOT(s, SEEK, Seek)(s, LARGE(0, 0), 1, at);
    SLOT(s, SEEK, Seek)(s, LARGE(0, 0), 2, size);
    SLOT(s, SEEK, Seek)(s, LARGE(0, 0), 0, NULL);
    SLOT(s, READ, Move)(s, buffer, 4200, &got);
    SLOT(s, SEEK, Seek)(s, LARGE(at[0], at[1]), 0, NULL);
    put(" ");
    value("position", at[0]);
    value("length", size[0]);
    value("readable", got);
    bytes(buffer, got);
    end();
}

static STREAM make(const char *what, const BYTE *data, DWORD size) {
    STREAM s;
    name(what);
    value("size", size);
    SetLastError(1234);
    s = SHCreateMemStream(data, size);
    answer(s != NULL);
    end();
    if (s != NULL) {
        show(s);
    }
    return s;
}

static void count(const char *what, STREAM s, int slot) {
    name(what);
    answer(SLOT(s, slot, Unary)(s));
    end();
}

static void queries(STREAM s) {
    static const struct {
        const char *what;
        GUID_ id;
    } ids[] = {
        {"IUnknown", {0x00000000, 0x00000000, 0x000000c0, 0x46000000}},
        {"ISequentialStream", {0x0c733a30, 0x11ce2a1c, 0xaa00e5ad, 0x3d774400}},
        {"IStream", {0x0000000c, 0x00000000, 0x000000c0, 0x46000000}},
        {"IStorage", {0x0000000b, 0x00000000, 0x000000c0, 0x46000000}},
        {"IPersist", {0x0000010c, 0x00000000, 0x000000c0, 0x46000000}},
        {"INoMarshal", {0xecc8691b, 0x4dc0c1db, 0xf6655e85, 0x49af51c5}},
        {"IInspectable", {0xaf86e2e0, 0x4c6ab12d, 0xdfd79e9b, 0x90f12fe6}},
        {"zero", {0, 0, 0, 0}},
    };
    STREAM other;
    int i;
    for (i = 0; i < 8; i++) {
        other = (STREAM)0x5555;
        name("query ");
        put(ids[i].what);
        SetLastError(1234);
        answer(SLOT(s, QUERY, Query)(s, ids[i].id, &other));
        put(other == s ? " same" : other == NULL ? " null" : other == (STREAM)0x5555 ? " kept" : " other");
        if (other != NULL && other != (STREAM)0x5555) {
            value("left", SLOT(other, RELEASE, Unary)(other));
        }
        end();
    }
}

static void copy(STREAM from, STREAM to, DWORD low, DWORD high) {
    DWORD got[2] = {0x11111111, 0x22222222}, done[2] = {0x33333333, 0x44444444};
    name("copyto");
    value("low", low);
    value("high", high);
    SetLastError(1234);
    answer(SLOT(from, COPYTO, Copy)(from, to, LARGE(low, high), got, done));
    value("got", got[0]);
    value("above", got[1]);
    value("done", done[0]);
    value("above", done[1]);
    end();
    show(from);
    show(to);
}

void entry(void) {
    static const DWORD origins[] = {0, 1, 2, 3, 0xffffffff};
    static const DWORD offsets[] = {0, 3, 10, 11, 100, 0x7fffffff, 0x80000000, 0xffffffff};
    STREAM s, t, clone;
    int i, j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 4200; i++) {
        pattern[i] = (BYTE)(i * 7 + 1);
    }
    s = make("null", NULL, 0);
    count("release", s, RELEASE);
    s = make("null", NULL, 5);
    count("release", s, RELEASE);
    s = make("empty", pattern, 0);
    write(s, 3);
    show(s);
    count("release", s, RELEASE);
    s = make("ten", pattern, 10);
    queries(s);
    count("addref", s, ADDREF);
    count("release", s, RELEASE);
    /* 読む */
    read(s, 0);
    read(s, 4);
    read(s, 4);
    read(s, 4);
    read(s, 4);
    read(s, 0);
    name("read null");
    answer(SLOT(s, READ, Move)(s, buffer, 1, NULL));
    end();
    /* 動かす: 初めの位置 5 から */
    for (i = 0; i < 5; i++) {
        for (j = 0; j < 8; j++) {
            SLOT(s, SEEK, Seek)(s, LARGE(5, 0), 0, NULL);
            seek(s, offsets[j], 0, origins[i]);
            show(s);
            SLOT(s, SEEK, Seek)(s, LARGE(5, 0), 0, NULL);
            seek(s, offsets[j], 0xffffffff, origins[i]);
            show(s);
            SLOT(s, SEEK, Seek)(s, LARGE(5, 0), 0, NULL);
            seek(s, offsets[j], 1, origins[i]);
            show(s);
        }
    }
    name("seek null");
    answer(SLOT(s, SEEK, Seek)(s, LARGE(2, 0), 0, NULL));
    end();
    show(s);
    /* 書く */
    write(s, 0);
    write(s, 3);
    show(s);
    name("write null");
    answer(SLOT(s, WRITE, Move)(s, pattern, 2, NULL));
    end();
    show(s);
    seek(s, 8, 0, 0);
    write(s, 5);
    show(s);
    seek(s, 20, 0, 0);
    read(s, 2);
    show(s);
    write(s, 0);
    show(s);
    seek(s, 20, 0, 0);
    write(s, 2);
    show(s);
    seek(s, 0, 0, 2);
    write(s, 4100);
    show(s);
    /* 長さ */
    set_size(s, 6, 0);
    show(s);
    write(s, 1);
    show(s);
    seek(s, 0, 0, 0);
    set_size(s, 12, 0);
    show(s);
    set_size(s, 12, 1);
    show(s);
    set_size(s, 0, 0);
    show(s);
    read(s, 1);
    set_size(s, 4, 0);
    show(s);
    /* 写す */
    count("release", s, RELEASE);
    s = make("source", pattern, 100);
    t = make("target", NULL, 0);
    copy(s, t, 10, 0);
    copy(s, t, 0, 0);
    copy(s, t, 200, 0);
    copy(s, t, 5, 0);
    seek(s, 0, 0, 0);
    seek(t, 1, 0, 0);
    copy(s, t, 0xffffffff, 0xffffffff);
    seek(s, 40, 0, 0);
    copy(s, t, 5, 1);
    seek(s, 40, 0, 0);
    copy(s, t, 0x80000000, 0);
    seek(s, 40, 0, 0);
    copy(s, t, 0, 1);
    seek(s, 40, 0, 0);
    seek(t, 400, 0, 0);
    copy(s, t, 3, 0);
    seek(s, 300, 0, 0);
    copy(s, t, 0, 0);
    seek(s, 90, 0, 0);
    name("copyto null");
    answer(SLOT(s, COPYTO, Copy)(s, t, 5, NULL, NULL));
    end();
    show(t);
    /* 他の関数 */
    for (i = 0; i < 3; i++) {
        name("commit");
        answer(SLOT(s, COMMIT, Flags)(s, (DWORD)i));
        end();
    }
    count("revert", s, REVERT);
    for (i = 0; i < 3; i++) {
        name("lock");
        answer(SLOT(s, LOCK, Region)(s, 0, 5, (DWORD)i));
        end();
        name("unlock");
        answer(SLOT(s, UNLOCK, Region)(s, 0, 5, (DWORD)i));
        end();
    }
    for (i = 0; i < 4; i++) {
        stat(s, (DWORD)i);
    }
    clone = (STREAM)0x5555;
    name("clone");
    answer(SLOT(s, CLONE, Clone)(s, &clone));
    put(clone == NULL ? " null" : clone == (STREAM)0x5555 ? " kept" : clone == s ? " same" : " other");
    end();
    if (clone != NULL && clone != (STREAM)0x5555) {
        show(clone);
        seek(clone, 1, 0, 0);
        write(clone, 2);
        show(clone);
        show(s);
        count("release clone", clone, RELEASE);
    }
    count("release", t, RELEASE);
    count("release", s, RELEASE);
    ExitProcess(42);
}
