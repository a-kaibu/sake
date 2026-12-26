/*
 * 矩形と枠の固定文 (SS_BLACKRECT から SS_WHITEFRAME) の絵と、描くときに親が受ける色の問いを問うゲスト (user32 の STATIC)。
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
#define WIDTH 200
#define CONTROLS 7

typedef struct {
    DWORD style;
    int x;
    int y;
    int cx;
    int cy;
    LPCSTR text;
} Item;

/* SS_BLACKRECT・SS_GRAYRECT・SS_WHITERECT・SS_BLACKFRAME・SS_GRAYFRAME・SS_WHITEFRAME と、幅か高さが 1 の矩形。 */
static const Item ITEMS[CONTROLS] = {
    {0x50000004u, 4, 4, 20, 10, "a"},
    {0x50000005u, 30, 4, 20, 10, "b"},
    {0x50000006u, 56, 4, 20, 10, "c"},
    {0x50000007u, 82, 4, 20, 10, "d"},
    {0x50000008u, 108, 4, 20, 10, "e"},
    {0x50000009u, 134, 4, 20, 10, "f"},
    {0x50000007u, 160, 4, 1, 10, ""},
};

IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);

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

/* 親が受けた WM_CTLCOLOR* (0x132 から 0x138) の番号と、子の ID を書く。 */
static LRESULT WINAPI parent_proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message >= 0x132u && message <= 0x138u) {
        put_value("ask", message);
        put_value(" id", (DWORD)GetDlgCtrlID((HWND)lparam));
        put("\r\n");
    }
    return DefWindowProcA(hwnd, message, wparam, lparam);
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
        BITMAPINFO1 info = {40, WIDTH, -24, 1, 32, 0, 0, 0, 0, 0, 0, {0}};
        memory = CreateCompatibleDC(dc);
        SelectObject(memory, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    }
    BitBlt(memory, 0, 0, WIDTH, 24, dc, 0, 0, 0x00CC0020u);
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
    static WNDCLASSA wc;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ctlframe: start\r\n");
    wc.proc = parent_proc;
    wc.instance = module;
    wc.background = (HANDLE)16;
    wc.class_name = CLASS_NAME;
    RegisterClassA(&wc);
    window = CreateWindowExA(8, CLASS_NAME, CLASS_NAME, 0x80000000u, 41, 40, WIDTH, 24, NULL, NULL, module, NULL);
    for (i = 0; i < CONTROLS; i++) {
        const Item *item = &ITEMS[i];
        items[i] = CreateWindowExA(0, "STATIC", item->text, item->style, item->x, item->y, item->cx, item->cy, window, (HMENU)(DWORD)(100 + i), module, NULL);
    }
    ShowWindow(window, 5);
    UpdateWindow(window);
    for (i = 0; i < CONTROLS; i++) {
        draw(i);
    }
    DestroyWindow(window);
    put("ctlframe: end\r\n");
    ExitProcess(42);
}
