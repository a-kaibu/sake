/*
 * cabinet の FDICreate・FDIIsCabinet・FDIDestroy。
 *
 * 呼ばれた関数を順に書き、各行の終わりに `=戻り値`、ERF (erfOper erfType fError) と、変わったときの最後のエラー (`!値`) を書く。
 * 呼び出しの前の ERF は 9 9 9。
 */
#include "row.h"

#define CDECL __cdecl

typedef void *HMODULE;
typedef unsigned short WORD;
typedef unsigned char BYTE;

IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE module, const char *name);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT DWORD WINAPI GetLastError(void);

typedef struct {
    int oper;
    int type;
    BOOL error;
} ERF;

typedef void *(CDECL *Alloc)(DWORD);
typedef void(CDECL *Free)(void *);
/* ファイルの番号は INT_PTR (番地の幅の符号つき整数)。 */
typedef __PTRDIFF_TYPE__ HF;
typedef HF(CDECL *Open)(char *, int, int);
typedef unsigned(CDECL *Read)(HF, void *, unsigned);
typedef unsigned(CDECL *Write)(HF, void *, unsigned);
typedef int(CDECL *Close)(HF);
typedef long(CDECL *Seek)(HF, long, int);

typedef struct {
    long size;
    WORD folders;
    WORD files;
    WORD set;
    WORD index;
    BOOL reserve;
    BOOL previous;
    BOOL next;
} INFO;

typedef void *(CDECL *Create)(Alloc, Free, Open, Read, Write, Close, Seek, int, ERF *);
typedef BOOL(CDECL *IsCabinet)(void *, HF, INFO *);
typedef BOOL(CDECL *Destroy)(void *);

static Create create;
static IsCabinet is_cabinet;
static Destroy destroy;

static BYTE arena[0x10000];
static DWORD used;
static int refuse_alloc;

static BYTE image[64];
static DWORD image_size;
static DWORD position;
static DWORD read_limit;
static int read_fails;

static void note(const char *name, DWORD value) {
    add(' ');
    add_text(name);
    add('(');
    add_number(value);
    add(')');
}

static void *given;

static void *CDECL give(DWORD size) {
    note("alloc", size);
    if (refuse_alloc || size > sizeof(arena) - used) {
        add('0');
        return NULL;
    }
    void *block = arena + used;
    used += (size + 15) & ~15u;
    given = block;
    return block;
}

static void CDECL take(void *block) {
    add_text(block == given ? " free(last)" : " free(other)");
}

static HF CDECL open_file(char *name, int flags, int mode) {
    add_text(" open ");
    add_text(name);
    note("flags", (DWORD)flags);
    note("mode", (DWORD)mode);
    position = 0;
    return 5;
}

static unsigned CDECL read_file(HF file, void *buffer, unsigned count) {
    add_text(" read");
    note("file", (DWORD)file);
    note("count", count);
    if (read_fails) {
        return (unsigned)-1;
    }
    DWORD left = position < image_size ? image_size - position : 0;
    DWORD got = count < left ? count : left;
    if (got > read_limit) {
        got = read_limit;
    }
    for (DWORD at = 0; at < got; at++) {
        ((BYTE *)buffer)[at] = image[position + at];
    }
    position += got;
    return got;
}

static unsigned CDECL write_file(HF file, void *buffer, unsigned count) {
    (void)buffer;
    add_text(" write");
    note("file", (DWORD)file);
    return count;
}

static int CDECL close_file(HF file) {
    add_text(" close");
    note("file", (DWORD)file);
    return 0;
}

static long CDECL seek_file(HF file, long offset, int origin) {
    add_text(" seek");
    note("file", (DWORD)file);
    note("offset", (DWORD)offset);
    note("origin", (DWORD)origin);
    position = origin == 0 ? (DWORD)offset : origin == 1 ? position + (DWORD)offset : image_size + (DWORD)offset;
    return (long)position;
}

static ERF erf;

static void answer(DWORD value) {
    DWORD error = GetLastError();
    add_text(" =");
    add_number(value);
    add_text(" erf=");
    add_number((DWORD)erf.oper);
    add(' ');
    add_number((DWORD)erf.type);
    add(' ');
    add_number((DWORD)erf.error);
    add_error(error);
    finish();
}

static void reset(const char *name) {
    add_text(name);
    erf.oper = 9;
    erf.type = 9;
    erf.error = 9;
    SetLastError(MARK);
}

static void *created(const char *name, int missing, int cpu, ERF *out) {
    reset(name);
    void *handle = create(missing == 0 ? NULL : give, missing == 1 ? NULL : take, missing == 2 ? NULL : open_file,
                          missing == 3 ? NULL : read_file, missing == 4 ? NULL : write_file, missing == 5 ? NULL : close_file,
                          missing == 6 ? NULL : seek_file, cpu, out);
    answer(handle != NULL);
    return handle;
}

static void put_word(DWORD at, DWORD value) {
    image[at] = (BYTE)value;
    image[at + 1] = (BYTE)(value >> 8);
}

static void put_long(DWORD at, DWORD value) {
    put_word(at, value);
    put_word(at + 2, value >> 16);
}

/* 36 バイトの見出しと、その後の 8 バイト。 */
static void header(void) {
    for (DWORD at = 0; at < sizeof(image); at++) {
        image[at] = 0;
    }
    image[0] = 'M';
    image[1] = 'S';
    image[2] = 'C';
    image[3] = 'F';
    put_long(8, 0x1234);
    put_long(16, 0x2c);
    image[24] = 3;
    image[25] = 1;
    put_word(26, 2);
    put_word(28, 5);
    put_word(32, 0xbeef);
    put_word(34, 7);
    image_size = 44;
    read_limit = 1000;
    read_fails = 0;
}

static INFO info;

static void asked(const char *name, void *handle) {
    BYTE *bytes = (BYTE *)&info;
    for (DWORD at = 0; at < sizeof(info); at++) {
        bytes[at] = 0xAA;
    }
    position = 0;
    reset(name);
    BOOL found = is_cabinet(handle, 5, &info);
    DWORD error = GetLastError();
    SetLastError(error);
    add_text(" info=");
    for (DWORD at = 0; at < sizeof(info); at++) {
        add_hex(bytes[at], 2);
    }
    answer((DWORD)found);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fdiopen: start\r\n");
    SetLastError(MARK);
    HMODULE cabinet = LoadLibraryA("cabinet.dll");
    DWORD left = GetLastError();
    add_text("module=");
    add(cabinet != NULL ? '1' : '0');
    add_error(left);
    finish();
    create = (Create)GetProcAddress(cabinet, "FDICreate");
    is_cabinet = (IsCabinet)GetProcAddress(cabinet, "FDIIsCabinet");
    destroy = (Destroy)GetProcAddress(cabinet, "FDIDestroy");

    void *handle = created("create", -1, -1, &erf);
    created("create.cpu0", -1, 0, &erf);
    created("create.cpu1", -1, 1, &erf);
    created("create.cpu7", -1, 7, &erf);
    created("create.no.free", 1, -1, &erf);
    created("create.no.open", 2, -1, &erf);
    created("create.no.read", 3, -1, &erf);
    created("create.no.write", 4, -1, &erf);
    created("create.no.close", 5, -1, &erf);
    created("create.no.seek", 6, -1, &erf);
    created("create.no.erf", -1, -1, NULL);
    refuse_alloc = 1;
    created("create.refused", -1, -1, &erf);
    refuse_alloc = 0;

    handle = created("handle", -1, -1, &erf);
    header();
    asked("is.good", handle);
    header();
    image_size = 36;
    asked("is.only.header", handle);
    for (DWORD size = 0; size < 36; size += 7) {
        header();
        image_size = size;
        add_text("is.short");
        add_number(size);
        asked("", handle);
    }
    header();
    image_size = 35;
    asked("is.short35", handle);
    header();
    image[0] = 'm';
    asked("is.signature", handle);
    header();
    image[3] = 0;
    asked("is.signature.end", handle);
    header();
    image[25] = 1;
    image[24] = 4;
    asked("is.version1.4", handle);
    header();
    image[25] = 2;
    image[24] = 0;
    asked("is.version2.0", handle);
    header();
    image[25] = 0;
    image[24] = 9;
    asked("is.version0.9", handle);
    header();
    image[25] = 1;
    image[24] = 0;
    asked("is.version1.0", handle);
    static const WORD flags[] = {1, 2, 3, 4, 5, 6, 7, 8, 0x8000, 0xffff};
    for (DWORD at = 0; at < sizeof(flags) / sizeof(flags[0]); at++) {
        header();
        put_word(30, flags[at]);
        add_text("is.flags.");
        add_number(flags[at]);
        asked("", handle);
    }
    header();
    put_long(4, 0xffffffff);
    put_long(12, 0xffffffff);
    put_long(20, 0xffffffff);
    asked("is.reserved", handle);
    header();
    put_long(8, 0);
    asked("is.size0", handle);
    header();
    put_long(8, 0xffffffff);
    asked("is.size.max", handle);
    header();
    put_word(26, 0);
    put_word(28, 0);
    asked("is.empty", handle);
    header();
    put_word(26, 0xffff);
    put_word(28, 0xffff);
    put_long(16, 0xffffffff);
    asked("is.far", handle);
    header();
    read_limit = 10;
    asked("is.pieces", handle);
    header();
    read_fails = 1;
    asked("is.read.fails", handle);

    header();
    image[0] = 'm';
    image[24] = 4;
    asked("is.signature.version", handle);
    header();
    image[24] = 4;
    put_word(30, 7);
    asked("is.version.flags", handle);
    void *second = created("second", -1, -1, &erf);
    add_text(second != handle ? "distinct" : "same");
    finish();
    reset("destroy.second");
    answer((DWORD)destroy(second));
    reset("destroy");
    answer((DWORD)destroy(handle));
    put("fdiopen: end\r\n");
    ExitProcess(42);
}
