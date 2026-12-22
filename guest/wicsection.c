/*
 * WICCreateBitmapFromSection(Ex) の測定: 拒む引数、共有メモリのどこを画素として読むか、書いた画素が共有メモリに見えるか、
 * 共有メモリの権利と求める権利の組、手放した後のハンドル。
 */
#include "wic.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT HANDLE WINAPI CreateFileMappingA(HANDLE file, LPVOID security, DWORD protect, DWORD high, DWORD low, LPCSTR name);
IMPORT LPVOID WINAPI MapViewOfFile(HANDLE mapping, DWORD access, DWORD high, DWORD low, SIZE_T size);
IMPORT HANDLE WINAPI CreateEventA(LPVOID security, BOOL manual, BOOL signaled, LPCSTR name);
IMPORT BOOL WINAPI UnmapViewOfFile(LPVOID base);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);

typedef HRESULT(WINAPI *PLAIN)(UINT, UINT, const GUID *, HANDLE, UINT, UINT, void **);
typedef HRESULT(WINAPI *WIDE)(UINT, UINT, const GUID *, HANDLE, UINT, UINT, DWORD, void **);

#define SIZE 0x20000u
#define ALL_ACCESS 0xf001fu

static PLAIN plain;
static WIDE wide;
static void *wic;

/* 作った物の大きさ・行の幅・始めの画素。 */
static void told(void *made) {
    unsigned char room[64];
    void *lock = NULL;
    WICRECT all = {0, 0, 0, 0};
    DWORD stride = FILLED, size = FILLED;
    unsigned char *at = FILL;
    HRESULT hr;
    describe("    ", made);
    line("    references", references(made));
    fill(room, 0xcc, sizeof room);
    SetLastError(MARK);
    show("    pixels", CALL4(made, COPY_PIXELS, NULL, 32, 64, room));
    bytes("     ", room, 64);
    CALL2(made, 3, &all.w, &all.h);
    SetLastError(MARK);
    hr = show("    read lock", CALL3(made, LOCK, &all, 1, &lock));
    if (hr == 0) {
        CALL1(lock, LOCK_STRIDE, &stride);
        CALL2(lock, LOCK_DATA, &size, &at);
        line("      stride", stride);
        line("      size", size);
        line("      low", (DWORD)at & 0xffffu);
        RELEASE(lock);
    }
    SetLastError(MARK);
}

static void tried(HANDLE section, DWORD w, DWORD h, const GUID *format, DWORD stride, DWORD offset) {
    void *made = FILL;
    line("width", w);
    line("  height", h);
    line("  stride", stride);
    line("  offset", offset);
    SetLastError(MARK);
    show("  answer", plain(w, h, format, section, stride, offset, &made));
    line("  out", placed(made));
    if (placed(made) == 1) {
        told(made);
        line("    release", RELEASE(made));
    }
}

static void sizes(HANDLE section) {
    static const DWORD cases[][4] = {{4, 2, 16, 0}, {4, 2, 0, 0}, {4, 2, 12, 0}, {4, 2, 15, 0}, {4, 2, 17, 0}, {4, 2, 18, 0}, {4, 2, 20, 0}, {4, 2, 32, 0},
        {4, 2, 16, 1}, {4, 2, 16, 2}, {4, 2, 16, 4}, {4, 2, 16, 0xfffc}, {4, 2, 16, 0x10000}, {4, 2, 16, 0x10004}, {4, 2, 16, 0x1ffe0}, {4, 2, 16, 0x1ffe4}, {4, 2, 16, 0x1fff0}, {4, 2, 32, 0x1ffd0},
        {4, 2, 16, 0x20000}, {4, 2, 16, 0x30000}, {4, 2, 16, 0xfffffff0u}, {0, 2, 16, 0}, {4, 0, 16, 0}, {0, 0, 0, 0}, {4, 0x2000, 16, 0}, {4, 0x2001, 16, 0},
        {4, 0x80000000u, 16, 0}, {0x80000000u, 2, 16, 0}, {4, 0x10000000, 16, 0}, {4, 0x0fffffff, 16, 0}, {4, 0x20000000, 16, 0}, {1, 1, 4, 0x1fffc}, {4, 2, 0x80000000u, 0}, {4, 1, 0x80000000u, 0}, {4, 1, 0x20000, 0}, {4, 1, 0x20004, 0},
        {4, 2, 0, 4}, {4, 2, 0, 0x10000}, {4, 2, 0, 0x10004}, {4, 2, 0, 0x20000}, {4, 2, 0, 0x20004}, {4, 2, 0, 0x30000}, {4, 1, 0xffffff00u, 0xffff}, {4, 1, 0xffff0000u, 0xffff}, {4, 1, 0xffff0001u, 0xffff},
        {4, 1, 0xffff0002u, 0xffff}, {4, 1, 0xffffffffu, 1}, {4, 1, 0xffffffffu, 0}, {4, 1, 0x80000000u, 0x30000}};
    DWORD i;
    for (i = 0; i < sizeof cases / sizeof *cases; i++) {
        tried(section, cases[i][0], cases[i][1], &formats[F_BGRA].guid, cases[i][2], cases[i][3]);
    }
}

static void kinds(HANDLE section) {
    static const GUID nothing = {0, 0, 0, {0}};
    DWORD i;
    put("formats\r\n");
    for (i = 0; i < FORMATS; i++) {
        void *made = FILL;
        put(formats[i].name);
        show("", plain(3, 2, &formats[i].guid, section, 32, 0, &made));
        line("  out", placed(made));
        if (placed(made) == 1) {
            told(made);
            RELEASE(made);
        }
        made = FILL;
        show("  odd stride", plain(3, 2, &formats[i].guid, section, 27, 0, &made));
        if (placed(made) == 1) {
            RELEASE(made);
        }
        SetLastError(MARK);
    }
    tried(section, 4, 2, &nothing, 16, 0);
}

static void nulls(HANDLE section) {
    void *made = FILL;
    put("null out\r\n");
    show("  answer", plain(4, 2, &formats[F_BGRA].guid, section, 16, 0, NULL));
    put("null section\r\n");
    show("  answer", plain(4, 2, &formats[F_BGRA].guid, NULL, 16, 0, &made));
    line("  out", placed(made));
    made = FILL;
    put("event\r\n");
    SetLastError(MARK);
    show("  answer", plain(4, 2, &formats[F_BGRA].guid, CreateEventA(NULL, 1, 0, NULL), 16, 0, &made));
    line("  out", placed(made));
    SetLastError(MARK);
    made = FILL;
    put("bad section\r\n");
    show("  answer", plain(4, 2, &formats[F_BGRA].guid, (HANDLE)0x5554, 16, 0, &made));
    line("  out", placed(made));
    made = FILL;
    put("invalid section\r\n");
    show("  answer", plain(4, 2, &formats[F_BGRA].guid, INVALID_HANDLE_VALUE, 16, 0, &made));
    line("  out", placed(made));
}

/* 断る訳が二つあるときの答えと、大きすぎる見え方の境。 */
static void orders(HANDLE section) {
    static const GUID nothing = {0, 0, 0, {0}};
    void *made = FILL;
    DWORD low = 0x20000, high = 0x80000000u;
    put("orders\r\n");
    SetLastError(MARK);
    show("  size and format", plain(0, 2, &nothing, section, 16, 0, &made));
    show("  overflow and format", plain(4, 2, &nothing, section, 0x80000000u, 0, &made));
    show("  span and format", plain(4, 2, &nothing, section, 16, 0x30000, &made));
    show("  format again", plain(4, 2, &nothing, section, 16, 0, &made));
    show("  section and format", plain(4, 2, &nothing, NULL, 16, 0, &made));
    show("  invalid and format", plain(4, 2, &nothing, INVALID_HANDLE_VALUE, 16, 0, &made));
    show("  overflow and section", plain(4, 2, &formats[F_BGRA].guid, NULL, 0x80000000u, 0, &made));
    show("  size and section", plain(0, 2, &formats[F_BGRA].guid, NULL, 16, 0, &made));
    show("  huge and section", plain(4, 1, &formats[F_BGRA].guid, NULL, 0x80000000u, 0, &made));
    show("  access and size", wide(0, 2, &formats[F_BGRA].guid, section, 16, 0, 2, &made));
    show("  access and section", wide(4, 2, &formats[F_BGRA].guid, NULL, 16, 0, 2, &made));
    show("  access and overflow", wide(4, 2, &formats[F_BGRA].guid, section, 0x80000000u, 0, 2, &made));
    show("  access and format", wide(4, 2, &nothing, section, 16, 0, 2, &made));
    line("  out", placed(made));
    while (high - low > 1) {
        DWORD middle = low + (high - low) / 2;
        plain(4, 1, &formats[F_BGRA].guid, section, middle, 0, &made);
        if (GetLastError() == 87) {
            high = middle;
        } else {
            low = middle;
        }
    }
    line("  too large", high);
    SetLastError(MARK);
}

/* 書いた画素が見え方に出るか。 */
static void shared(HANDLE section, unsigned char *view) {
    void *made = NULL, *lock = NULL, *palette = NULL;
    WICRECT all = {0, 0, 4, 2};
    DWORD size = 0;
    unsigned char *at = NULL, room[32];
    put("shared\r\n");
    show("  answer", plain(4, 2, &formats[F_BGRA].guid, section, 16, 0x20, (void **)&made));
    if (made == NULL) {
        return;
    }
    view[0x20] = 0x5a;
    CALL4(made, COPY_PIXELS, NULL, 16, 32, room);
    line("  seen", room[0]);
    SetLastError(MARK);
    if (show("  write lock", CALL3(made, LOCK, &all, 2, &lock)) == 0) {
        CALL2(lock, LOCK_DATA, &size, &at);
        at[1] = 0xa5;
        line("  other view", at != view + 0x20);
        line("  written", view[0x21]);
        RELEASE(lock);
    }
    SetLastError(MARK);
    show("  resolution", CALL4(made, SET_RESOLUTION, 0, 0x40590000u, 0, 0x40590000u) );
    CALL1(wic, NEW_PALETTE, &palette);
    CALL2(palette, PALETTE_PREDEFINED, 3, 0);
    show("  palette", CALL1(made, SET_PALETTE, palette));
    RELEASE(palette);
    SetLastError(MARK);
    line("  closed", (DWORD)CloseHandle(section));
    view[0x22] = 0x77;
    CALL4(made, COPY_PIXELS, NULL, 16, 32, room);
    line("  still", room[2]);
    line("  release", RELEASE(made));
}

static void rights(void) {
    static const DWORD protects[] = {2, 4, 8};
    static const DWORD wanted[] = {0, 1, 2, 4, 6, 8, 0x10, 0xf001f, 0x80000000u, 0x40000000u, 0xc0000000u, 0xffffffffu};
    DWORD i, k;
    void *made;
    for (i = 0; i < 3; i++) {
        HANDLE section = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, protects[i], 0, SIZE, NULL);
        line("protect", protects[i]);
        made = FILL;
        SetLastError(MARK);
        show("  plain", plain(4, 2, &formats[F_BGRA].guid, section, 16, 0, &made));
        line("    out", placed(made));
        if (placed(made) == 1) {
            RELEASE(made);
        }
        for (k = 0; k < sizeof wanted / sizeof *wanted; k++) {
            WICRECT all = {0, 0, 4, 2};
            void *lock = NULL;
            made = FILL;
            line("  wanted", wanted[k]);
            SetLastError(MARK);
            show("    answer", wide(4, 2, &formats[F_BGRA].guid, section, 16, 0, wanted[k], &made));
            line("    out", placed(made));
            if (placed(made) == 1) {
                if (show("    read", CALL3(made, LOCK, &all, 1, &lock)) == 0) {
                    RELEASE(lock);
                }
                SetLastError(MARK);
                if (show("    write", CALL3(made, LOCK, &all, 2, &lock)) == 0) {
                    RELEASE(lock);
                }
                RELEASE(made);
            }
        }
        CloseHandle(section);
    }
}

void entry(void) {
    HANDLE module, section;
    unsigned char *view;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    module = LoadLibraryA("windowscodecs.dll");
    plain = (PLAIN)GetProcAddress(module, "WICCreateBitmapFromSection");
    wide = (WIDE)GetProcAddress(module, "WICCreateBitmapFromSectionEx");
    section = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, 4, 0, SIZE, NULL);
    view = MapViewOfFile(section, 6, 0, 0, 0);
    for (i = 0; i < 512; i++) {
        view[i] = (unsigned char)(i * 37 + 11);
        view[SIZE - 512 + i] = (unsigned char)(i * 13 + 5);
        view[0xff00 + i] = (unsigned char)(i * 7 + 3);
    }
    SetLastError(MARK);
    nulls(section);
    sizes(section);
    kinds(section);
    orders(section);
    rights();
    shared(section, view);
    UnmapViewOfFile(view);
    RELEASE(wic);
    ExitProcess(42);
}
