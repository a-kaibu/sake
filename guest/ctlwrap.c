/*
 * 幅に入らない文字の固定文 (SS_LEFT・SS_CENTER・SS_RIGHT・SS_LEFTNOWORDWRAP) の折り返しと切り取りの絵を問うゲスト
 * (user32 の STATIC)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef struct {
    LONG height;
    LONG width;
    LONG escapement;
    LONG orientation;
    LONG weight;
    unsigned char italic;
    unsigned char underline;
    unsigned char strike;
    unsigned char charset;
    unsigned char out_precision;
    unsigned char clip_precision;
    unsigned char quality;
    unsigned char pitch;
    char face[32];
} LOGFONTA;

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

IMPORT LRESULT WINAPI DefDlgProcA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, LPCSTR text);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT HANDLE WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HANDLE dc);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT HANDLE WINAPI CreateFontIndirectA(const LOGFONTA *font);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT HANDLE WINAPI CreateDIBSection(HANDLE dc, const BITMAPINFO1 *info, UINT usage, void **bits, HANDLE section, DWORD offset);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE object);
IMPORT BOOL WINAPI DeleteObject(HANDLE object);
IMPORT BOOL WINAPI DeleteDC(HANDLE dc);
IMPORT BOOL WINAPI BitBlt(HANDLE to, int x, int y, int cx, int cy, HANDLE from, int from_x, int from_y, DWORD rop);
IMPORT BOOL WINAPI GdiFlush(void);
IMPORT DWORD WINAPI GetTextColor(HANDLE dc);
IMPORT DWORD WINAPI GetBkColor(HANDLE dc);
IMPORT DWORD WINAPI SetTextColor(HANDLE dc, DWORD color);
IMPORT DWORD WINAPI SetBkColor(HANDLE dc, DWORD color);
IMPORT int WINAPI GetBkMode(HANDLE dc);
IMPORT HANDLE WINAPI GetCurrentObject(HANDLE dc, UINT kind);

#define CLASS_NAME "SakeCtlWrap"
#define WM_SETFONT 0x0030u
#define WIDTH 420
#define CONTROLS 12
#define HEIGHT 230
/* この番号から後の固定文にはフォントを選ばず、既定のフォント (SYSTEM_FONT) で描かせる。 */
#define STOCK_FROM 7

typedef struct {
    DWORD style;
    int x;
    int y;
    int cx;
    int cy;
    LPCSTR text;
} Item;

#define SENTENCE "Castle of the Winds is a shareware product,  it is not freeware.  Enjoy it and register."

/* 左・中央・右寄せの複数行、入り切らない高さ、幅より長い単語、空白の並び、既定のフォント、折り返さない文字 (改行・タブ・&)。 */
static const Item ITEMS[CONTROLS] = {
    {0x50000000u, 4, 2, 130, 70, SENTENCE},
    {0x50000001u, 140, 3, 131, 70, SENTENCE},
    {0x50000002u, 280, 4, 129, 70, SENTENCE},
    {0x50000000u, 4, 80, 130, 20, SENTENCE},
    {0x50000000u, 140, 80, 60, 40, "a Supercalifragilisticexpialidocious b"},
    {0x50000001u, 210, 80, 90, 40, "one   two     three four five"},
    {0x50000000u, 310, 80, 100, 33, "Trailing words here "},
    {0x50000000u, 4, 121, 200, 48, SENTENCE},
    {0x50000002u, 210, 121, 170, 48, SENTENCE},
    {0x5000000Cu, 4, 176, 130, 48, SENTENCE},
    {0x5000000Cu, 140, 176, 130, 48, "a && &b c\td\ne f"},
    {0x5000008Cu, 280, 176, 130, 48, "a && &b c\td\ne f"},
};

static HWND window;
static HWND items[CONTROLS];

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

/* 窓のクライアントの画素を写し、子の長方形を書く。 */
static void draw(int index) {
    static DWORD *bits;
    static HANDLE memory;
    static DWORD last[WIDTH];
    const Item *item = &ITEMS[index];
    HANDLE dc = GetDC(window);
    int x;
    int y;
    if (memory == NULL) {
        BITMAPINFO1 info = {40, WIDTH, -HEIGHT, 1, 32, 0, 0, 0, 0, 0, 0, {0}};
        memory = CreateCompatibleDC(dc);
        SelectObject(memory, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    }
    BitBlt(memory, 0, 0, WIDTH, HEIGHT, dc, 0, 0, 0x00CC0020u);
    GdiFlush();
    ReleaseDC(window, dc);
    put_value("draw", (DWORD)index);
    put("\r\n");
    for (y = 0; y < item->cy; y++) {
        const DWORD *row = &bits[(item->y + y) * WIDTH + item->x];
        int equal = y != 0;
        for (x = 0; equal && x < item->cx; x++) {
            equal = (row[x] & 0xFFFFFFu) == last[x];
        }
        if (equal) {
            put("=\r\n");
            continue;
        }
        for (x = 0; x < item->cx;) {
            DWORD color = row[x] & 0xFFFFFFu;
            int run = 0;
            while (x < item->cx && (row[x] & 0xFFFFFFu) == color) {
                last[x] = color;
                x++;
                run++;
            }
            put(color == 0xF0F0F0u ? "." : color == 0 ? "#" : color == 0xFFFFFFu ? "W" : color == 0xE3E3E3u ? "l" : color == 0xA0A0A0u ? "s" : color == 0x696969u ? "d" : "?");
            if (color != 0xF0F0F0u && color != 0 && color != 0xFFFFFFu && color != 0xE3E3E3u && color != 0xA0A0A0u && color != 0x696969u) {
                put_hex(color);
            }
            put_dec(run);
            put(" ");
        }
        put("\r\n");
    }
}

void entry(void) {
    HINSTANCE module = GetModuleHandleA(NULL);
    LOGFONTA face = {12, 0, 0, 0, 400, 0, 0, 0, 0x80, 4, 0, 0, 0, "MS Gothic"};
    static WNDCLASSA wc;
    HANDLE font;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ctlwrap: start\r\n");
    wc.proc = DefWindowProcA;
    wc.instance = module;
    wc.background = (HANDLE)16;
    wc.class_name = CLASS_NAME;
    RegisterClassA(&wc);
    font = CreateFontIndirectA(&face);
    window = CreateWindowExA(8, CLASS_NAME, CLASS_NAME, 0x80000000u, 41, 40, WIDTH, HEIGHT, NULL, NULL, module, NULL);
    for (i = 0; i < CONTROLS; i++) {
        const Item *item = &ITEMS[i];
        items[i] = CreateWindowExA(0, "STATIC", item->text, item->style, item->x, item->y, item->cx, item->cy, window, (HMENU)(DWORD)(100 + i), module, NULL);
        if (i < STOCK_FROM) {
            SendMessageA(items[i], WM_SETFONT, (WPARAM)font, 0);
        }
    }
    ShowWindow(window, 5);
    UpdateWindow(window);
    for (i = 0; i < CONTROLS; i++) {
        draw(i);
    }
    DestroyWindow(window);
    put("ctlwrap: end\r\n");
    ExitProcess(42);
}
