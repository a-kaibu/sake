/*
 * メモリのメタファイルの再生 (SetMetaFileBitsEx と PlayMetaFile、gdi32)。Win16 の Castle of the Winds は、伸縮する DC (MM_ANISOTROPIC) に
 * 折れ線・楕円・長方形のメタファイルを描く。
 *
 * 同じ種類のレコードで自分の絵を組み、白く塗った DIB に表示の範囲を変えて再生し、答えと再生の後の DC の状態と、画素を行ごとに色と
 * 続く数で書く (前の行と同じなら =)。
 */
#include "gdi.h"
#include "paint.h"
#include "out.h"

IMPORT int WINAPI SaveDC(HDC dc);
IMPORT BOOL WINAPI RestoreDC(HDC dc, int saved);
IMPORT int WINAPI SetMapMode(HDC dc, int mode);
IMPORT int WINAPI GetMapMode(HDC dc);
IMPORT BOOL WINAPI SetViewportExtEx(HDC dc, int cx, int cy, void *old);
IMPORT BOOL WINAPI GetViewportExtEx(HDC dc, LONG *size);
IMPORT BOOL WINAPI GetWindowExtEx(HDC dc, LONG *size);
IMPORT BOOL WINAPI GetWindowOrgEx(HDC dc, POINT *at);
IMPORT int WINAPI GetROP2(HDC dc);
IMPORT int WINAPI GetBkMode(HDC dc);
IMPORT DWORD WINAPI GetTextColor(HDC dc);
IMPORT DWORD WINAPI GetBkColor(HDC dc);
IMPORT int WINAPI GetPolyFillMode(HDC dc);
IMPORT int WINAPI GetStretchBltMode(HDC dc);
IMPORT HGDIOBJ WINAPI GetCurrentObject(HDC dc, UINT kind);
IMPORT HANDLE WINAPI SetMetaFileBitsEx(UINT size, const void *bits);
IMPORT BOOL WINAPI PlayMetaFile(HDC dc, HANDLE file);
IMPORT BOOL WINAPI DeleteMetaFile(HANDLE file);

typedef struct {
    DWORD size;
    LONG width;
    LONG height;
    unsigned short planes;
    unsigned short bits;
    DWORD compression;
    DWORD image_size;
    LONG x_per_meter;
    LONG y_per_meter;
    DWORD used;
    DWORD important;
    DWORD colors[1];
} BITMAPINFO1;

#define MARK 1234u
#define WIDTH 200
#define HEIGHT 160

static DWORD *bits;
static HDC memory;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_dec(int value) {
    char digits[12];
    int at = 11;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value != 0);
    put(&digits[at]);
}

static void picture(void) {
    static DWORD last[WIDTH];
    int x;
    int y;
    GdiFlush();
    for (y = 0; y < HEIGHT; y++) {
        const DWORD *row = &bits[y * WIDTH];
        int equal = y != 0;
        for (x = 0; equal && x < WIDTH; x++) {
            equal = (row[x] & 0xFFFFFFu) == last[x];
        }
        if (equal) {
            put("=\r\n");
            continue;
        }
        for (x = 0; x < WIDTH;) {
            DWORD color = row[x] & 0xFFFFFFu;
            int run = 0;
            while (x < WIDTH && (row[x] & 0xFFFFFFu) == color) {
                last[x] = color;
                x++;
                run++;
            }
            if (color == 0xFFFFFFu) {
                put(".");
            } else if (color == 0xFF0000u) {
                put("#");
            } else if (color == 0xFFFF00u) {
                put("y");
            } else {
                put("?");
                put_hex(color);
            }
            put_dec(run);
            put(" ");
        }
        put("\r\n");
    }
}


static unsigned short file[2048];
static int used;
static int longest;

static void start(void) {
    used = 9;
    longest = 0;
}

static void record(int function, int count, const short *words) {
    int size = count + 3;
    int i;
    file[used] = (unsigned short)size;
    file[used + 1] = 0;
    file[used + 2] = (unsigned short)function;
    for (i = 0; i < count; i++) {
        file[used + 3 + i] = (unsigned short)words[i];
    }
    used += size;
    if (size > longest) {
        longest = size;
    }
}

#define RECORD(function, ...) \
    do { \
        const short words_[] = {__VA_ARGS__}; \
        record(function, (int)(sizeof words_ / sizeof words_[0]), words_); \
    } while (0)

static HANDLE finish(void) {
    record(0, 0, 0);
    file[0] = 1;
    file[1] = 9;
    file[2] = 0x300;
    file[3] = (unsigned short)used;
    file[4] = 0;
    file[5] = 3;
    file[6] = (unsigned short)longest;
    file[7] = 0;
    file[8] = 0;
    return SetMetaFileBitsEx((UINT)used * 2u, file);
}

/* 通しの絵。座標は (-8,-8) から (408,328) の中。 */
static HANDLE whole(void) {
    start();
    RECORD(0x626, 15, 2, 0x4241);
    RECORD(0x20B, -8, -8);
    RECORD(0x20C, 336, 416);
    record(0x1E, 0, 0);
    RECORD(0x103, 8);
    RECORD(0x201, -1, 255);
    RECORD(0x209, 0, 0);
    RECORD(0x107, 3);
    RECORD(0x104, 13);
    RECORD(0x106, 1);
    RECORD(0x102, 2);
    record(0x1E, 0, 0);
    RECORD(0x2FA, 6, 8, 8, 0, 0);
    RECORD(0x12D, 0);
    RECORD(0x325, 2, 16, 16, 200, 16);
    RECORD(0x325, 3, 16, 48, 100, 120, 200, 48);
    RECORD(0x2FA, 6, 8, 8, 0, 255);
    RECORD(0x12D, 1);
    RECORD(0x1F0, 0);
    RECORD(0x325, 2, 16, 150, 200, 260);
    RECORD(0x2FA, 2, 0, 0, 255, 0);
    RECORD(0x12D, 0);
    RECORD(0x1F0, 1);
    RECORD(0x102, 1);
    RECORD(0x325, 2, 16, 290, 380, 290);
    RECORD(0x2FC, 0, -1, 255, -1);
    RECORD(0x12D, 1);
    RECORD(0x2FA, 5, 0, 0, -1, 255);
    RECORD(0x12D, 2);
    RECORD(0x1F0, 0);
    RECORD(0x418, 200, 360, 120, 240);
    RECORD(0x2FA, 6, 8, 8, -256, 0);
    RECORD(0x12D, 0);
    RECORD(0x1F0, 2);
    RECORD(0x418, 110, 390, 20, 250);
    RECORD(0x41B, 280, 390, 220, 250);
    RECORD(0x102, 2);
    RECORD(0x325, 6, 40, 200, 70, 170, 100, 230, 130, 180, 160, 240, 190, 190);
    RECORD(0x2FC, 1, 0, 0, 0);
    RECORD(0x12D, 2);
    RECORD(0x1F0, 1);
    RECORD(0x41B, 150, 230, 90, 150);
    RECORD(0x127, -1);
    RECORD(0x127, -1);
    return finish();
}

static void state(HGDIOBJ pen, HGDIOBJ brush) {
    LONG window[2] = {0, 0};
    LONG view[2] = {0, 0};
    POINT origin = {0, 0};
    GetWindowExtEx(memory, window);
    GetViewportExtEx(memory, view);
    GetWindowOrgEx(memory, &origin);
    put_value(" mode", (DWORD)GetMapMode(memory));
    put_value(" orgx", (DWORD)origin.x);
    put_value(" orgy", (DWORD)origin.y);
    put_value(" winx", (DWORD)window[0]);
    put_value(" winy", (DWORD)window[1]);
    put_value(" viewx", (DWORD)view[0]);
    put_value(" viewy", (DWORD)view[1]);
    put_value(" rop", (DWORD)GetROP2(memory));
    put_value(" bk", (DWORD)GetBkMode(memory));
    put_value(" text", GetTextColor(memory));
    put_value(" back", GetBkColor(memory));
    put_value(" fill", (DWORD)GetPolyFillMode(memory));
    put_value(" stretch", (DWORD)GetStretchBltMode(memory));
    put_value(" pen", GetCurrentObject(memory, 1) == pen);
    put_value(" brush", GetCurrentObject(memory, 2) == brush);
}

static void play(const char *name, HANDLE meta, int cx, int cy) {
    HGDIOBJ pen;
    HGDIOBJ brush;
    BOOL got;
    DWORD error;
    int saved;
    int i;
    for (i = 0; i < WIDTH * HEIGHT; i++) {
        bits[i] = 0xFFFFFFu;
    }
    saved = SaveDC(memory);
    SetMapMode(memory, 8);
    SetViewportExtEx(memory, cx, cy, NULL);
    pen = GetCurrentObject(memory, 1);
    brush = GetCurrentObject(memory, 2);
    SetLastError(MARK);
    got = PlayMetaFile(memory, meta);
    error = GetLastError();
    put("-- ");
    put(name);
    put_value(" got", (DWORD)got);
    put_value(" error", error);
    state(pen, brush);
    put("\r\n");
    RestoreDC(memory, saved);
    picture();
}

void entry(void) {
    BITMAPINFO1 info = {40, WIDTH, -HEIGHT, 1, 32, 0, 0, 0, 0, 0, 0, {0}};
    HDC screen;
    HANDLE meta;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("playmeta: start\r\n");
    screen = GetDC(NULL);
    memory = CreateCompatibleDC(screen);
    SelectObject(memory, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    SetLastError(MARK);
    meta = SetMetaFileBitsEx(8, file);
    put_value("short null", meta == NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    meta = whole();
    put_value("made", meta != NULL);
    put("\r\n");
    play("half", meta, 200, 160);
    play("small", meta, 52, 42);
    play("large", meta, 400, 320);
    put_value("deleted", (DWORD)DeleteMetaFile(meta));
    put("\r\n");
    ReleaseDC(NULL, screen);
    put("playmeta: end\r\n");
    ExitProcess(42);
}
