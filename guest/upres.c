/*
 * kernel32 の BeginUpdateResource・UpdateResource・EndUpdateResource (A・W 版) のゲスト。自分の実行ファイルの写しの
 * 資源を書き換えて、書き直されたファイルの見出し・節の表・資源の節のバイトを書く。失敗する呼び方は戻り値と最後の
 * エラーと、ファイルが変わったかを書く。
 */
#include "out.h"

IMPORT BOOL WINAPI CopyFileA(LPCSTR from, LPCSTR to, BOOL fail);
IMPORT DWORD WINAPI GetFileSize(HANDLE file, DWORD *high);
IMPORT HANDLE WINAPI BeginUpdateResourceA(LPCSTR name, BOOL delete_existing);
IMPORT HANDLE WINAPI BeginUpdateResourceW(const unsigned short *name, BOOL delete_existing);
IMPORT BOOL WINAPI UpdateResourceA(HANDLE update, const void *type, const void *name, DWORD language, const void *data, DWORD size);
IMPORT BOOL WINAPI UpdateResourceW(HANDLE update, const void *type, const void *name, DWORD language, const void *data, DWORD size);
IMPORT BOOL WINAPI EndUpdateResourceA(HANDLE update, BOOL discard);
IMPORT BOOL WINAPI EndUpdateResourceW(HANDLE update, BOOL discard);

#define MARK 1234u
#define ID(n) ((const void *)(DWORD)(n))
#define COUNT(list) (sizeof(list) / sizeof((list)[0]))
#define ROOM 0x20000u

static unsigned char before[ROOM];
static unsigned char after[ROOM];
static DWORD before_size;
static DWORD after_size;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static DWORD read_all(const char *name, unsigned char *into) {
    HANDLE file = CreateFileA(name, 0x80000000u, 1, NULL, 3, 0x80u, NULL);
    DWORD size, got = 0, i;
    if (file == (HANDLE)(long)-1) {
        return 0;
    }
    for (i = 0; i < ROOM; i++) {
        into[i] = 0;
    }
    size = GetFileSize(file, NULL);
    ReadFile(file, into, size < ROOM ? size : ROOM, &got, NULL);
    CloseHandle(file);
    return got;
}

static DWORD dword(const unsigned char *bytes, DWORD at) {
    return (DWORD)bytes[at] | (DWORD)bytes[at + 1] << 8 | (DWORD)bytes[at + 2] << 16 | (DWORD)bytes[at + 3] << 24;
}

static void put_byte(unsigned char value) {
    char text[3];
    text[0] = "0123456789abcdef"[value >> 4];
    text[1] = "0123456789abcdef"[value & 15];
    text[2] = 0;
    put(text);
}

/* 0 だけでない行を 16 バイトずつ書く。 */
static void put_bytes(const unsigned char *bytes, DWORD from, DWORD length) {
    DWORD at, i;
    for (at = 0; at < length; at += 16) {
        DWORD any = 0;
        for (i = 0; i < 16 && at + i < length; i++) {
            any |= bytes[from + at + i];
        }
        if (any == 0) {
            continue;
        }
        put_value("  +", at);
        put(" ");
        for (i = 0; i < 16 && at + i < length; i++) {
            put_byte(bytes[from + at + i]);
        }
        put("\r\n");
    }
}

/* 書き直されたファイル `after` を、元の `before` との違いと、資源の節のバイトで書く。 */
static void report(void) {
    DWORD nt, opt, count, table, rsrc, i, at;
    put_value(" size", after_size);
    put_value(" was", before_size);
    put("\r\n");
    if (after_size == 0 || after_size > ROOM) {
        return;
    }
    nt = dword(after, 0x3c);
    opt = nt + 24;
    count = dword(after, nt + 6) & 0xFFFFu;
    table = opt + (dword(after, nt + 20) & 0xFFFFu);
    put_value(" sections", count);
    put_value(" image", dword(after, opt + 56));
    put_value(" data", dword(after, opt + 8));
    put_value(" sum", dword(after, opt + 64));
    put("\r\n");
    for (at = 0; at < 0x400; at += 4) {
        if (dword(after, at) != dword(before, at)) {
            put_value(" header+", at);
            put_value(" now", dword(after, at));
            put_value(" was", dword(before, at));
            put("\r\n");
        }
    }
    rsrc = dword(after, opt + 96 + 16);
    put_value(" rsrc.va", rsrc);
    put_value(" rsrc.size", dword(after, opt + 96 + 20));
    put("\r\n");
    for (i = 0; i < count; i++) {
        DWORD entry = table + 40 * i;
        DWORD va = dword(after, entry + 12), vsize = dword(after, entry + 8);
        DWORD raw_size = dword(after, entry + 16), raw = dword(after, entry + 20);
        char name[9];
        DWORD k, same = 1;
        for (k = 0; k < 8; k++) {
            name[k] = (char)after[entry + k];
        }
        name[8] = 0;
        put(" section ");
        put(name);
        put_value(" va", va);
        put_value(" vsize", vsize);
        put_value(" raw", raw);
        put_value(" rawsize", raw_size);
        put_value(" flags", dword(after, entry + 36));
        if (rsrc >= va && rsrc < va + (vsize > raw_size ? vsize : raw_size)) {
            put("\r\n");
            put_bytes(after, raw, raw_size);
        } else {
            for (k = 0; k < raw_size && raw + k < ROOM; k++) {
                DWORD old = dword(before, table + 40 * i + 20) + k;
                if (old < ROOM && after[raw + k] != before[old]) {
                    same = 0;
                }
            }
            put_value(" same", same);
            put("\r\n");
        }
    }
    {
        DWORD last = table + 40 * (count - 1);
        DWORD end = dword(after, last + 20) + dword(after, last + 16);
        if (after_size > end) {
            put_value(" overlay", after_size - end);
            put("\r\n");
            put_bytes(after, end, after_size - end);
        }
    }
}

static void fresh(const char *name) {
    static char own[300];
    GetModuleFileNameA(NULL, own, sizeof own);
    CopyFileA(own, name, 0);
    before_size = read_all(name, before);
}

static void shown(const char *title, BOOL result) {
    DWORD error = GetLastError();
    put(title);
    put_value(" result", (DWORD)result);
    put_value(" error", error);
    put("\r\n");
}

static void finish(const char *name, HANDLE update, BOOL discard) {
    SetLastError(MARK);
    shown("end", EndUpdateResourceA(update, discard));
    after_size = read_all(name, after);
    report();
}

static HANDLE begin(const char *name, BOOL delete_existing) {
    HANDLE update;
    SetLastError(MARK);
    update = BeginUpdateResourceA(name, delete_existing);
    shown("begin", update != NULL);
    return update;
}

static BOOL set(HANDLE update, const void *type, const void *name, DWORD language, const void *data, DWORD size) {
    BOOL result;
    SetLastError(MARK);
    result = UpdateResourceA(update, type, name, language, data, size);
    shown(" update", result);
    return result;
}

static const char LONG_DATA[] = "0123456789abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnopqrstuvwxyz";

void entry(void) {
    HANDLE update;
    static const unsigned short wide_name[] = {'w', '.', 'e', 'x', 'e', 0};
    static const unsigned short wide_type[] = {'w', 'i', 'd', 'e', 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("upres: start\r\n");

    put("== unchanged\r\n");
    fresh("a.exe");
    update = begin("a.exe", 0);
    finish("a.exe", update, 0);

    put("== replace and add\r\n");
    fresh("b.exe");
    update = begin("b.exe", 0);
    set(update, ID(10), "alpha", 0x409, "new", 3);
    set(update, ID(10), ID(5), 0x409, "five", 4);
    set(update, "zed", ID(2), 0x411, LONG_DATA, sizeof LONG_DATA - 1);
    set(update, ID(10), "alpha", 0x407, "de", 2);
    set(update, ID(10), ID(20), 0, "", 0);
    finish("b.exe", update, 0);

    put("== remove\r\n");
    fresh("c.exe");
    update = begin("c.exe", 0);
    set(update, ID(10), "alpha", 0x409, NULL, 0);
    set(update, ID(10), "alpha", 0x409, NULL, 0);
    set(update, ID(10), "never", 0x409, NULL, 0);
    set(update, ID(11), "alpha", 0x409, NULL, 0);
    set(update, ID(10), ID(10), 0x411, NULL, 0);
    finish("c.exe", update, 0);

    put("== delete existing\r\n");
    fresh("d.exe");
    update = begin("d.exe", 1);
    set(update, ID(10), "only", 0x409, "1234567", 7);
    set(update, ID(10), "only", 0x409, "123456789", 9);
    finish("d.exe", update, 0);

    put("== delete existing, nothing added\r\n");
    fresh("e.exe");
    update = begin("e.exe", 1);
    finish("e.exe", update, 0);

    put("== discard\r\n");
    fresh("f.exe");
    update = begin("f.exe", 0);
    set(update, ID(10), "alpha", 0x409, "x", 1);
    finish("f.exe", update, 1);

    put("== large\r\n");
    fresh("g.exe");
    update = begin("g.exe", 0);
    set(update, ID(10), "big", 0x409, before, 0x3001);
    finish("g.exe", update, 0);

    put("== wide\r\n");
    fresh("w.exe");
    SetLastError(MARK);
    update = BeginUpdateResourceW(wide_name, 0);
    shown("begin", update != NULL);
    SetLastError(MARK);
    shown(" update", UpdateResourceW(update, wide_type, ID(1), 0x409, "wide", 4));
    SetLastError(MARK);
    shown("end", EndUpdateResourceW(update, 0));
    after_size = read_all("w.exe", after);
    report();

    put("== errors\r\n");
    SetLastError(MARK);
    shown("begin.missing", BeginUpdateResourceA("nothing.exe", 0) != NULL);
    SetLastError(MARK);
    shown("begin.directory", BeginUpdateResourceA(".", 0) != NULL);
    SetLastError(MARK);
    shown("begin.null", BeginUpdateResourceA(NULL, 0) != NULL);
    SetLastError(MARK);
    shown("begin.empty", BeginUpdateResourceA("", 0) != NULL);
    {
        HANDLE file = CreateFileA("t.exe", 0x40000000u, 0, NULL, 2, 0x80u, NULL);
        DWORD written = 0;
        WriteFile(file, "plain text", 10, &written, NULL);
        CloseHandle(file);
    }
    SetLastError(MARK);
    shown("begin.text", BeginUpdateResourceA("t.exe", 0) != NULL);
    SetLastError(MARK);
    shown("begin.text.delete", BeginUpdateResourceA("t.exe", 1) != NULL);
    SetLastError(MARK);
    shown("update.bad", UpdateResourceA((HANDLE)0x1234, ID(10), ID(1), 0x409, "x", 1));
    SetLastError(MARK);
    shown("update.null", UpdateResourceA(NULL, ID(10), ID(1), 0x409, "x", 1));
    SetLastError(MARK);
    shown("end.bad", EndUpdateResourceA((HANDLE)0x1234, 0));
    SetLastError(MARK);
    shown("end.null", EndUpdateResourceA(NULL, 0));
    fresh("h.exe");
    update = begin("h.exe", 0);
    set(update, ID(10), ID(1), 0x409, NULL, 5);
    set(update, ID(10), ID(1), 0x409, (const void *)0x1000, 5);
    set(update, ID(10), ID(1), 0x409, "abc", 0);
    set(update, (const void *)0x20000000, ID(1), 0x409, "abc", 3);
    set(update, ID(10), (const void *)0x20000000, 0x409, "abc", 3);
    set(update, "#12", "#13", 0x10409, "hash", 4);
    finish("h.exe", update, 0);
    SetLastError(MARK);
    shown("end.again", EndUpdateResourceA(update, 0));
    SetLastError(MARK);
    shown("update.after", UpdateResourceA(update, ID(10), ID(1), 0x409, "x", 1));
    put("upres: end\r\n");
    ExitProcess(0);
}
