/* ImageGetDigestStream のゲストの共通部分。 */
#pragma once
#include "out.h"

typedef BOOL (WINAPI *SINK)(void *, unsigned char *, DWORD);
IMPORT BOOL WINAPI ImageGetDigestStream(HANDLE file, DWORD level, SINK sink, void *handle);

#define IMAGE 0x1400
static unsigned char image[IMAGE];
static DWORD size;
static DWORD calls, stop_at, stop_error;

typedef struct { const char *name; DWORD raw, raw_size, vsize, vaddr, flags; } SECTION;
typedef struct { DWORD index, rva, size; } DIRECTORY;

static void half(DWORD at, DWORD v) { image[at] = (unsigned char)v; image[at + 1] = (unsigned char)(v >> 8); }
static void word(DWORD at, DWORD v) { half(at, v); half(at + 2, v >> 16); }

static void hex(DWORD v, int digits) {
    static const char d[] = "0123456789abcdef";
    char t[12];
    for (int i = 0; i < digits; i++) t[i] = d[(v >> (4 * (digits - 1 - i))) & 15];
    t[digits] = 0;
    put(t);
}

static BOOL WINAPI sink(void *handle, unsigned char *bytes, DWORD n) {
    calls++;
    DWORD mixed = 0x811c9dc5u;
    for (DWORD i = 0; i < n; i++) mixed = (mixed ^ bytes[i]) * 0x01000193u;
    put("  c "); hex(n, 4); put(" "); hex(mixed, 8); put(handle == (void *)0x1234 ? "" : " BADHANDLE");
    put("\r\n");
    if (calls == stop_at) { if (stop_error) SetLastError(stop_error); return 0; }
    return 1;
}

typedef struct {
    int plus;
    DWORD directories;
    DWORD optional;
    int nsections;
    const SECTION *sections;
    int ndirs;
    const DIRECTORY *dirs;
    DWORD file_size;
    DWORD lfanew;
} SHAPE;

static DWORD opt_at, sect_at;

static void build(const SHAPE *s) {
    for (DWORD i = 0; i < IMAGE; i++) image[i] = 0;
    /* 見出しの外は、番地ごとに違う 0 でないバイト */
    for (DWORD i = 0; i < IMAGE; i += 4) word(i, 0xa5000000u | (i * 0x101u + 0x11u));
    DWORD pe = s->lfanew;
    for (DWORD i = 0; i < pe; i++) image[i] = (unsigned char)(i * 3 + 1);
    image[0] = 'M'; image[1] = 'Z';
    word(0x3c, pe);
    for (DWORD i = pe; i < pe + 24 + s->optional; i++) image[i] = 0;
    image[pe] = 'P'; image[pe + 1] = 'E';
    half(pe + 4, s->plus ? 0x8664 : 0x14c);
    half(pe + 6, (DWORD)s->nsections);
    word(pe + 8, 0x11111111);
    half(pe + 20, s->optional);
    half(pe + 22, 0x102);
    DWORD o = pe + 24;
    opt_at = o;
    half(o, s->plus ? 0x20b : 0x10b);
    image[o + 2] = 14;
    word(o + 4, 0x200); word(o + 8, 0x300); word(o + 12, 0x400); word(o + 16, 0x1000);
    word(o + 32, 0x1000); word(o + 36, 0x200);
    half(o + 40, 4); half(o + 48, 4);
    word(o + 56, 0x9000); word(o + 60, 0x400); word(o + 64, 0x11223344);
    half(o + 68, 3);
    DWORD dirs = s->plus ? 108 : 92;
    word(o + dirs, s->directories);
    for (int i = 0; i < s->ndirs; i++) {
        word(o + dirs + 4 + 8 * s->dirs[i].index, s->dirs[i].rva);
        word(o + dirs + 8 + 8 * s->dirs[i].index, s->dirs[i].size);
    }
    sect_at = o + s->optional;
    for (int n = 0; n < s->nsections; n++) {
        DWORD h = sect_at + 40 * (DWORD)n;
        const SECTION *c = &s->sections[n];
        for (DWORD i = 0; i < 40; i++) image[h + i] = 0;
        for (int i = 0; i < 8 && c->name[i]; i++) image[h + i] = (unsigned char)c->name[i];
        word(h + 8, c->vsize); word(h + 12, c->vaddr); word(h + 16, c->raw_size); word(h + 20, c->raw);
        word(h + 24, 0x12340000 + n); word(h + 28, 0x56780000 + n); half(h + 32, 0x9a); half(h + 34, 0xbc);
        word(h + 36, c->flags);
    }
    size = s->file_size;
}

static void run(const char *what, DWORD level) {
    static const char NAME[] = "imagedigest.bin";
    HANDLE f = CreateFileA(NAME, GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
    DWORD done = 0;
    WriteFile(f, image, size, &done, NULL);
    SetFilePointer(f, 19, NULL, 0);
    calls = 0;
    put(what); put(" level "); hex(level, 4); put("\r\n");
    SetLastError(0x5a5a5a5a);
    BOOL ok = ImageGetDigestStream(f, level, sink, (void *)0x1234);
    DWORD error = GetLastError();
    put("  = "); hex((DWORD)ok, 1); put(" err "); hex(error, 8);
    put(" pos "); hex(SetFilePointer(f, 0, NULL, 1), 8); put(" size "); hex(GetFileSize(f, NULL), 4); put("\r\n");
    CloseHandle(f);
}

#define CODE 0x60000020u
#define DATA 0xc0000040u
#define RO 0x40000040u

static const SECTION base_sections[] = {
    {".data", 0x800, 0x200, 0x100, 0x2000, DATA},
    {".text", 0x400, 0x200, 0x180, 0x1000, CODE},
    {".bss", 0, 0, 0x100, 0x3000, 0xc0000080u},
    {".rsrc", 0xa00, 0x200, 0x200, 0x4000, RO},
    {".debug", 0xc00, 0x200, 0x200, 0x5000, 0x42000040u},
    {".rdata", 0x600, 0x200, 0x200, 0x6000, RO},
};
static const DIRECTORY base_dirs[] = {
    {0, 0x6010, 0x20}, {1, 0x6040, 0x28}, {2, 0x4000, 0x100}, {4, 0xf00, 0x40},
    {5, 0x6100, 0x20}, {6, 0x6120, 0x1c}, {12, 0x6180, 0x10},
};

static void imports(void) {
    /* .rdata (raw 0x600, rva 0x6000) に取り込み表を作る */
    word(0x640, 0x6080); word(0x644, 0x2222); word(0x648, 0x3333); word(0x64c, 0x60a0); word(0x650, 0x60c0);
    for (DWORD i = 0x654; i < 0x668; i += 4) word(i, 0);
    word(0x680, 0x60b0); word(0x684, 0x80000007u); word(0x688, 0);
    word(0x6c0, 0x60b0); word(0x6c4, 0x80000007u); word(0x6c8, 0);
    for (DWORD i = 0; i < 16; i++) image[0x6a0 + i] = (unsigned char)"KERNEL32.dll\0\0\0\0"[i];
    half(0x6b0, 0x55); for (DWORD i = 0; i < 12; i++) image[0x6b2 + i] = (unsigned char)"ExitProcess\0"[i];
    /* デバッグの表: 0x6120 に一つ、中身は .debug の中 */
    word(0x720, 0); word(0x724, 0x77); half(0x728, 1); half(0x72a, 2); word(0x72c, 2);
    word(0x730, 0x40); word(0x734, 0x5010); word(0x738, 0xc10);
}

#define COUNT(a) (int)(sizeof(a) / sizeof(a[0]))

static SHAPE base(void) {
    SHAPE s = {0, 16, 224, COUNT(base_sections), base_sections, COUNT(base_dirs), base_dirs, 0x1000, 0x80};
    return s;
}

static void shaped(const char *what, const SHAPE *s, DWORD level) {
    build(s);
    imports();
    run(what, level);
}

