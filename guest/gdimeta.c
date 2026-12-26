/*
 * メタファイル (WMF と EMF) の作り方と中身。
 *
 * ファイルの名前を渡すメタファイルは、ここでは空の名前だけを測る。
 * 「名前=返り値 最後のエラー」の後に、バイト列は 16 進で出す。ハンドルの数値は出さず、0 かどうかだけを出す。
 */
#include "widen.h"

typedef void *HMETA;
IMPORT HDC WINAPI CreateMetaFileA(LPCSTR file);
IMPORT HMETA WINAPI CloseMetaFile(HDC dc);
IMPORT BOOL WINAPI DeleteMetaFile(HMETA meta);
IMPORT UINT WINAPI GetMetaFileBitsEx(HMETA meta, UINT size, void *data);
IMPORT HDC WINAPI CreateEnhMetaFileA(HDC reference, LPCSTR file, const RECT *frame, LPCSTR description);
IMPORT HDC WINAPI CreateEnhMetaFileW(HDC reference, const unsigned short *file, const RECT *frame, const unsigned short *description);
IMPORT HMETA WINAPI CloseEnhMetaFile(HDC dc);
IMPORT BOOL WINAPI DeleteEnhMetaFile(HMETA meta);
IMPORT UINT WINAPI GetEnhMetaFileBits(HMETA meta, UINT size, BYTE *data);
IMPORT UINT WINAPI GetEnhMetaFileHeader(HMETA meta, UINT size, void *header);
IMPORT DWORD WINAPI GetObjectType(HGDIOBJ object);
IMPORT BOOL WINAPI GetCurrentPositionEx(HDC dc, POINT *point);
IMPORT BOOL WINAPI DeleteDC(HDC dc);
IMPORT BOOL WINAPI DeleteObject(HGDIOBJ object);
IMPORT HDC WINAPI GetDC(void *window);

static BYTE bytes[4096];

static void hex(const BYTE *data, int count) {
    int i;
    for (i = 0; i < count; i++) {
        ch("0123456789ABCDEF"[data[i] >> 4]);
        ch("0123456789ABCDEF"[data[i] & 15]);
    }
}

static void report(const char *tag, LONG a, LONG result) {
    DWORD error = GetLastError();
    name(tag, a, 0, 0);
    ch('=');
    num(result);
    ch(' ');
    num((LONG)error);
    flush();
}

static void clear(void) {
    int i;
    for (i = 0; i < (int)sizeof bytes; i++) {
        bytes[i] = 0xCD;
    }
}

/* 閉じたメタファイルの大きさ、中身、ヘッダー。 */
static void shown(const char *tag, LONG a, HMETA meta, int enhanced) {
    UINT size, got;
    SetLastError(7777);
    report(tag, a, meta != NULL);
    if (!meta) {
        return;
    }
    report("type", a, (LONG)GetObjectType(meta));
    SetLastError(7777);
    size = enhanced ? GetEnhMetaFileBits(meta, 0, NULL) : GetMetaFileBitsEx(meta, 0, NULL);
    report("size", a, (LONG)size);
    clear();
    SetLastError(7777);
    got = enhanced ? GetEnhMetaFileBits(meta, size - 1, bytes) : GetMetaFileBitsEx(meta, size - 1, bytes);
    report("short", a, (LONG)got);
    name("shortbytes", a, 0, 0);
    ch('=');
    hex(bytes, 12);
    flush();
    clear();
    SetLastError(7777);
    got = enhanced ? GetEnhMetaFileBits(meta, sizeof bytes, bytes) : GetMetaFileBitsEx(meta, sizeof bytes, bytes);
    report("got", a, (LONG)got);
    name("bytes", a, 0, 0);
    ch('=');
    hex(bytes, (int)got);
    flush();
    if (enhanced) {
        SetLastError(7777);
        report("headersize", a, (LONG)GetEnhMetaFileHeader(meta, 0, NULL));
        clear();
        SetLastError(7777);
        got = GetEnhMetaFileHeader(meta, 40, bytes);
        report("headershort", a, (LONG)got);
        name("headershortbytes", a, 0, 0);
        ch('=');
        hex(bytes, 48);
        flush();
        clear();
        SetLastError(7777);
        got = GetEnhMetaFileHeader(meta, sizeof bytes, bytes);
        report("headerfull", a, (LONG)got);
    }
}

static void header(HMETA meta, LONG tag, UINT size) {
    UINT got;
    clear();
    SetLastError(7777);
    got = GetEnhMetaFileHeader(meta, size, bytes);
    report("h", tag * 1000 + (LONG)size, (LONG)got);
    name("hbytes", tag * 1000 + (LONG)size, 0, 0);
    ch('=');
    hex(bytes, 140);
    flush();
}

/* 始点から引いた線だけのメタファイル。 */
static void bounded(LONG tag, LONG x0, LONG y0, LONG x1, LONG y1, int draw) {
    HDC dc = CreateEnhMetaFileA(NULL, NULL, NULL, NULL);
    HMETA meta;
    MoveToEx(dc, x0, y0, NULL);
    if (draw) {
        LineTo(dc, x1, y1);
    }
    meta = CloseEnhMetaFile(dc);
    shown("bound", tag, meta, 1);
    DeleteEnhMetaFile(meta);
}

static void lines(HDC dc, LONG a, LONG far) {
    POINT old = {-1, -1}, now = {-1, -1};
    SetLastError(7777);
    report("move", a, MoveToEx(dc, 3, 4, &old));
    name("old", a, 0, 0);
    ch('=');
    num(old.x);
    ch(',');
    num(old.y);
    flush();
    report("line", a, LineTo(dc, 20, 30));
    report("line", a, LineTo(dc, -5, far));
    report("current", a, GetCurrentPositionEx(dc, &now));
    name("now", a, 0, 0);
    ch('=');
    num(now.x);
    ch(',');
    num(now.y);
    flush();
    report("move2", a, MoveToEx(dc, 100, -100, &old));
    name("old2", a, 0, 0);
    ch('=');
    num(old.x);
    ch(',');
    num(old.y);
    flush();
}

void entry(void) {
    static const unsigned short text[] = {'a', 'p', 'p', 0, 'p', 'i', 'c', 't', 'u', 'r', 'e', 0, 0};
    static const RECT frame = {10, 20, 3000, 4000};
    HDC dc, screen;
    HMETA meta;
    out = GetStdHandle((DWORD)-11);
    screen = GetDC(NULL);

    SetLastError(7777);
    dc = CreateMetaFileA(NULL);
    report("createwmf", 0, dc != NULL);
    report("typewmfdc", 0, (LONG)GetObjectType(dc));
    meta = CloseMetaFile(dc);
    shown("wmf", 0, meta, 0);
    SetLastError(7777);
    report("deletewmf", 0, DeleteMetaFile(meta));
    SetLastError(7777);
    report("deletetwice", 0, DeleteMetaFile(meta));

    dc = CreateMetaFileA(NULL);
    lines(dc, 1, 7);
    meta = CloseMetaFile(dc);
    shown("wmf", 1, meta, 0);
    SetLastError(7777);
    report("wrongdelete", 1, DeleteEnhMetaFile(meta));
    SetLastError(7777);
    report("wrongbits", 1, (LONG)GetEnhMetaFileBits(meta, 0, NULL));
    DeleteMetaFile(meta);

    dc = CreateMetaFileA(NULL);
    lines(dc, 2, 70000);
    meta = CloseMetaFile(dc);
    shown("wmf", 2, meta, 0);
    DeleteMetaFile(meta);

    SetLastError(7777);
    dc = CreateEnhMetaFileW(NULL, NULL, NULL, NULL);
    report("createemf", 0, dc != NULL);
    report("typeemfdc", 0, (LONG)GetObjectType(dc));
    meta = CloseEnhMetaFile(dc);
    shown("emf", 0, meta, 1);
    SetLastError(7777);
    report("deleteemf", 0, DeleteEnhMetaFile(meta));
    SetLastError(7777);
    report("deletetwice", 1, DeleteEnhMetaFile(meta));

    dc = CreateEnhMetaFileW(NULL, NULL, NULL, NULL);
    lines(dc, 3, 7);
    meta = CloseEnhMetaFile(dc);
    shown("emf", 1, meta, 1);
    SetLastError(7777);
    report("wrongdelete", 2, DeleteMetaFile(meta));
    DeleteEnhMetaFile(meta);

    dc = CreateEnhMetaFileW(screen, NULL, &frame, text);
    lines(dc, 4, 70000);
    meta = CloseEnhMetaFile(dc);
    shown("emf", 2, meta, 1);
    DeleteEnhMetaFile(meta);

    dc = CreateEnhMetaFileA(NULL, NULL, NULL, "x\0yz\0");
    meta = CloseEnhMetaFile(dc);
    shown("emf", 3, meta, 1);
    DeleteEnhMetaFile(meta);

    {
        static const UINT sizes[] = {99, 100, 107, 108, 109, 119, 120, 135, 136, 137, 4000};
        unsigned i;
        dc = CreateEnhMetaFileW(NULL, NULL, &frame, text);
        meta = CloseEnhMetaFile(dc);
        for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
            header(meta, 1, sizes[i]);
        }
        DeleteEnhMetaFile(meta);
        dc = CreateEnhMetaFileA(NULL, NULL, NULL, "\0");
        meta = CloseEnhMetaFile(dc);
        shown("emptydesc", 0, meta, 1);
        DeleteEnhMetaFile(meta);
        dc = CreateEnhMetaFileA(NULL, NULL, NULL, "a\0b\0");
        meta = CloseEnhMetaFile(dc);
        shown("onedesc", 0, meta, 1);
        DeleteEnhMetaFile(meta);
    }
    bounded(0, 5, 6, 0, 0, 0);
    bounded(1, 5, 6, 5, 6, 1);
    bounded(2, -128, -96, 128, 96, 1);
    bounded(3, -64, -48, 64, 48, 1);
    bounded(4, -1024, -768, 1024, 768, 1);
    bounded(5, 512, 384, 1, 1, 1);
    bounded(6, 100000, -100000, -100000, 100000, 1);
    {
        static const RECT backwards = {300, 400, 10, 20};
        dc = CreateEnhMetaFileA(NULL, NULL, &backwards, NULL);
        LineTo(dc, 10, 10);
        meta = CloseEnhMetaFile(dc);
        shown("backwards", 0, meta, 1);
        DeleteEnhMetaFile(meta);
    }
    dc = CreateMetaFileA("");
    report("emptypath", 0, dc != NULL);
    dc = CreateEnhMetaFileA(NULL, "", NULL, NULL);
    report("emptypath", 1, dc != NULL);
    {
        static const UINT small[] = {1, 87, 88};
        unsigned i;
        dc = CreateEnhMetaFileA(NULL, NULL, NULL, NULL);
        meta = CloseEnhMetaFile(dc);
        for (i = 0; i < sizeof small / sizeof small[0]; i++) {
            header(meta, 2, small[i]);
            report("hsmall", (LONG)small[i], 0);
        }
        SetLastError(7777);
        report("delobj", 0, DeleteObject(meta));
        SetLastError(7777);
        report("delobj", 1, (LONG)GetObjectType(meta));
        DeleteEnhMetaFile(meta);
        dc = CreateMetaFileA(NULL);
        SetLastError(7777);
        report("delobj", 2, DeleteObject(dc));
        SetLastError(7777);
        report("delobj", 3, (LONG)GetObjectType(dc));
        meta = CloseMetaFile(dc);
        SetLastError(7777);
        report("delobj", 4, DeleteObject(meta));
        SetLastError(7777);
        report("delobj", 5, (LONG)GetObjectType(meta));
        SetLastError(7777);
        report("delobj", 6, (LONG)GetMetaFileBitsEx(meta, 0, NULL));
        SetLastError(7777);
        report("delobj", 7, DeleteMetaFile(meta));
        SetLastError(7777);
        report("deadtype", 0, (LONG)GetObjectType(meta));
    }
    {
        static const RECT frames[] = {
            {10, 10, 10, 10}, {10, 10, 9, 20}, {10, 10, 20, 9}, {0, 0, 0, 100},
            {-5, -6, 7, 8}, {300, 400, 10, 20},
        };
        unsigned i;
        for (i = 0; i < sizeof frames / sizeof frames[0]; i++) {
            SetLastError(7777);
            dc = CreateEnhMetaFileA(NULL, NULL, &frames[i], NULL);
            report("framed", (LONG)i, dc != NULL);
            if (!dc) {
                continue;
            }
            LineTo(dc, 10, 10);
            SetLastError(7777);
            meta = CloseEnhMetaFile(dc);
            shown("framedemf", (LONG)i, meta, 1);
            SetLastError(7777);
            report("framedagain", (LONG)i, CloseEnhMetaFile(dc) != NULL);
            DeleteEnhMetaFile(meta);
        }
    }
    SetLastError(7777);
    dc = CreateEnhMetaFileA((HDC)0x1234, NULL, NULL, NULL);
    report("badreference", 0, dc != NULL);
    SetLastError(7777);
    report("closenull", 0, CloseMetaFile(NULL) != NULL);
    SetLastError(7777);
    report("closenull", 1, CloseEnhMetaFile(NULL) != NULL);
    SetLastError(7777);
    report("closescreen", 0, CloseMetaFile(screen) != NULL);
    SetLastError(7777);
    report("closescreen", 1, CloseEnhMetaFile(screen) != NULL);
    dc = CreateMetaFileA(NULL);
    SetLastError(7777);
    report("closewrong", 0, CloseEnhMetaFile(dc) != NULL);
    SetLastError(7777);
    report("deletedc", 0, DeleteDC(dc));
    SetLastError(7777);
    report("closedeleted", 0, CloseMetaFile(dc) != NULL);
    SetLastError(7777);
    report("nullbits", 0, (LONG)GetMetaFileBitsEx(NULL, 0, NULL));
    SetLastError(7777);
    report("nullbits", 1, (LONG)GetEnhMetaFileBits(NULL, 0, NULL));
    SetLastError(7777);
    report("nullheader", 0, (LONG)GetEnhMetaFileHeader(NULL, 0, NULL));
    SetLastError(7777);
    report("nulldelete", 0, DeleteMetaFile(NULL));
    SetLastError(7777);
    report("nulldelete", 1, DeleteEnhMetaFile(NULL));
    ExitProcess(42);
}
