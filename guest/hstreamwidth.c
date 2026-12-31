/*
 * ole32 の HGLOBAL の上の流れ (CreateStreamOnHGlobal・GetHGlobalFromStream と IStream の全ての関数) を、番地の幅に依らない形で呼ぶゲスト。
 * 答えの HRESULT・最後のエラー・読み書きした数・位置・大きさ・中身を書く。
 */
#include "out.h"
#include "user.h"

typedef unsigned char BYTE;
typedef void ***STREAM;
typedef unsigned long long ULARGE;
typedef DWORD GUID_[4];

IMPORT DWORD WINAPI CreateStreamOnHGlobal(void *memory, DWORD delete_on_release, STREAM *stream);
IMPORT DWORD WINAPI GetHGlobalFromStream(STREAM stream, void **memory);
IMPORT void *WINAPI GlobalAlloc(UINT flags, __SIZE_TYPE__ size);
IMPORT void *WINAPI GlobalLock(void *memory);
IMPORT BOOL WINAPI GlobalUnlock(void *memory);
IMPORT __SIZE_TYPE__ WINAPI GlobalSize(void *memory);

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

static BYTE buffer[64];
static BYTE pattern[64];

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

static void call(const char *what, DWORD result) {
    put(what);
    answer(result);
    end();
}

static void seek(STREAM s, DWORD low, DWORD high, DWORD origin) {
    DWORD at[2] = {0xaaaaaaaa, 0xbbbbbbbb};
    DWORD result;
    name("seek");
    value("by", low);
    value("from", origin);
    SetLastError(1234);
    result = SLOT(s, SEEK, Seek)(s, LARGE(low, high), origin, at);
    answer(result);
    value("at", at[0]);
    value("above", at[1]);
    end();
}

static void read(STREAM s, DWORD count) {
    DWORD got = 0xcccccccc, result, i, sum = 0;
    for (i = 0; i < sizeof buffer; i++) {
        buffer[i] = 0xee;
    }
    name("read");
    value("count", count);
    SetLastError(1234);
    result = SLOT(s, READ, Move)(s, buffer, count, &got);
    answer(result);
    value("got", got);
    for (i = 0; i < 40; i++) {
        sum = sum * 31 + buffer[i];
    }
    value("sum", sum);
    end();
}

static void write(STREAM s, DWORD count) {
    DWORD done = 0xcccccccc, result;
    name("write");
    value("count", count);
    SetLastError(1234);
    result = SLOT(s, WRITE, Move)(s, pattern, count, &done);
    answer(result);
    value("done", done);
    end();
}

static void stat(STREAM s) {
    DWORD info[STATSTG_WORDS];
    DWORD result, i;
    for (i = 0; i < STATSTG_WORDS; i++) {
        info[i] = 0xcccccccc;
    }
    name("stat");
    result = SLOT(s, STAT, Stat)(s, info, 1);
    answer(result);
    for (i = 0; i < STATSTG_WORDS; i++) {
        value("w", info[i]);
    }
    end();
}

static void block(STREAM s) {
    void *memory = (void *)1;
    DWORD result, i, sum = 0;
    const BYTE *data;
    name("block");
    result = GetHGlobalFromStream(s, &memory);
    answer(result);
    value("size", (DWORD)GlobalSize(memory));
    data = GlobalLock(memory);
    for (i = 0; i < (DWORD)GlobalSize(memory) && i < 40; i++) {
        sum = sum * 31 + data[i];
    }
    GlobalUnlock(memory);
    value("sum", sum);
    end();
}

static STREAM made(const char *what, void *memory, DWORD own) {
    STREAM s = (STREAM)1;
    DWORD result;
    name(what);
    result = CreateStreamOnHGlobal(memory, own, &s);
    answer(result);
    value("some", s != 0 && s != (STREAM)1);
    end();
    return s;
}

static void query(STREAM s, const char *what, const DWORD *iid) {
    STREAM got = (STREAM)1;
    DWORD result;
    name(what);
    result = SLOT(s, QUERY, Query)(s, iid, &got);
    answer(result);
    value("null", got == 0);
    value("same", got == s);
    end();
    if (result == 0) {
        SLOT(got, RELEASE, Unary)(got);
    }
}

static void copy(STREAM from, STREAM to, DWORD low, DWORD high) {
    DWORD got[2] = {0xcccccccc, 0xcccccccc}, put_words[2] = {0xcccccccc, 0xcccccccc};
    DWORD result;
    name("copy");
    value("count", low);
    SetLastError(1234);
    result = SLOT(from, COPYTO, Copy)(from, to, LARGE(low, high), got, put_words);
    answer(result);
    value("read", got[0]);
    value("read above", got[1]);
    value("written", put_words[0]);
    end();
}

void entry(void) {
    static const GUID_ unknown = {0, 0, 0x000000c0, 0x46000000};
    static const GUID_ stream_iid = {0x0000000c, 0, 0x000000c0, 0x46000000};
    static const GUID_ marshal = {0x00000003, 0, 0x000000c0, 0x46000000};
    STREAM s, other, twin = (STREAM)1;
    void *memory;
    BYTE *data;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof pattern; i++) {
        pattern[i] = (BYTE)(0xa0 + i);
    }
    memory = GlobalAlloc(2, 20);
    data = GlobalLock(memory);
    for (i = 0; i < 20; i++) {
        data[i] = (BYTE)(0x40 + i);
    }
    GlobalUnlock(memory);
    call("create null out", CreateStreamOnHGlobal(0, 1, 0));
    s = made("create", memory, 1);
    query(s, "unknown", unknown);
    query(s, "stream", stream_iid);
    query(s, "marshal", marshal);
    call("add", SLOT(s, ADDREF, Unary)(s));
    call("release", SLOT(s, RELEASE, Unary)(s));
    block(s);
    stat(s);
    read(s, 8);
    seek(s, 4, 0, 0);
    read(s, 30);
    seek(s, 0xfffffffcu, 0xffffffffu, 2);
    write(s, 12);
    block(s);
    stat(s);
    seek(s, 40, 0, 0);
    write(s, 0);
    block(s);
    seek(s, 0, 0, 0);
    call("set size", SLOT(s, SETSIZE, Size)(s, LARGE(10, 0)));
    stat(s);
    block(s);
    other = made("create empty", 0, 1);
    seek(s, 2, 0, 0);
    copy(s, other, 5, 0);
    copy(s, other, 100, 0);
    seek(s, 40, 0, 0);
    copy(s, other, 4, 0);
    seek(s, 0, 0, 0);
    copy(s, other, 0xffffffffu, 0xffffffffu);
    stat(other);
    block(other);
    call("clone", SLOT(s, CLONE, Clone)(s, &twin));
    seek(twin, 0, 0, 1);
    seek(twin, 1, 0, 0);
    read(twin, 3);
    seek(s, 0, 0, 1);
    call("commit", SLOT(s, COMMIT, Flags)(s, 0));
    call("revert", SLOT(s, REVERT, Unary)(s));
    call("lock", SLOT(s, LOCK, Region)(s, 0, 4, 1));
    call("unlock", SLOT(s, UNLOCK, Region)(s, 0, 4, 1));
    call("clone null", SLOT(s, CLONE, Clone)(s, 0));
    call("block null", GetHGlobalFromStream(0, &memory));
    call("block null out", GetHGlobalFromStream(s, 0));
    call("release twin", SLOT(twin, RELEASE, Unary)(twin));
    SetLastError(1234);
    call("release other", SLOT(other, RELEASE, Unary)(other));
    SetLastError(1234);
    call("release", SLOT(s, RELEASE, Unary)(s));
    ExitProcess(42);
}
