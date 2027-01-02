/*
 * 重なる子のウィンドウの WS_CLIPSIBLINGS (user32)。
 *
 * Castle of the Winds の持ち物の窓は、地図や状態の欄の上に重なる子のウィンドウ。下の子を描き直すときに上の子の所に描かないかを、
 * 親の DC の画素で比べる。場面は、見せた後、下の子を消して描き直した後、下の子の DC を黒く塗った後、下の子の枠を描き直した後。
 * 下の子に WS_CLIPSIBLINGS がある組と無い組を並べ、GetClipBox の答えも書く。
 */
#include "winlog.h"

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

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetScrollRange(HWND hwnd, int bar, int min, int max, BOOL redraw);
IMPORT int WINAPI SetScrollPos(HWND hwnd, int bar, int pos, BOOL redraw);
IMPORT int WINAPI GetScrollPos(HWND hwnd, int bar);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, LPCSTR text);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT HANDLE WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HANDLE dc);
IMPORT void *WINAPI GetStockObject(int object);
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

#define WIDTH 200


IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT BOOL WINAPI RedrawWindow(HWND hwnd, const RECT *rect, HANDLE region, UINT flags);
IMPORT int WINAPI FillRect(HANDLE dc, const RECT *rect, HBRUSH brush);
IMPORT int WINAPI GetClipBox(HANDLE dc, RECT *rect);

#define WIDTH 200
#define HEIGHT 100

static void put_number(const char *name, DWORD value) {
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

/* 親のクライアントの左上の 200x100 を写して、行ごとに色と続く数を書く (前の行と同じなら =)。 */
static void draw(HWND window, const char *name) {
    static DWORD *bits;
    static HANDLE memory;
    static DWORD last[WIDTH];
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
    put(name);
    put("\r\n");
    for (y = 0; y < HEIGHT; y++) {
        const DWORD *row = &bits[y * WIDTH];
        int equal = y != 0;
        for (x = 0; equal && x < WIDTH; x++) {
            equal = (row[x] & 0xFFFFFFu) == last[x];
        }
        if (equal) {
            continue;
        }
        put_dec(y);
        put(":");
        for (x = 0; x < WIDTH;) {
            DWORD color = row[x] & 0xFFFFFFu;
            int run = 0;
            while (x < WIDTH && (row[x] & 0xFFFFFFu) == color) {
                last[x] = color;
                x++;
                run++;
            }
            put(" ");
            put_hex(color);
            put("x");
            put_dec(run);
        }
        put("\r\n");
    }
}

static void clip_box(const char *name, HWND window) {
    HANDLE dc = GetDC(window);
    RECT box;
    DWORD kind = (DWORD)GetClipBox(dc, &box);
    ReleaseDC(window, dc);
    put(name);
    put_number(".kind", kind);
    put_rect(" box", &box);
    put("\r\n");
}

static HWND make(const char *class_name, HWND parent, DWORD style, int x, int y, int cx, int cy) {
    HWND child = CreateWindowExA(0, class_name, "", 0x50800000u | style, x, y, cx, cy, parent, NULL, GetModuleHandleA(NULL), NULL);
    return child;
}

static void scenes(HWND owner, HWND lower, HWND upper, const char *tag) {
    RECT whole = {0, 0, 200, 100};
    HANDLE dc;
    put(tag);
    put(GetWindow(owner, 5) == upper ? " upper.on.top\r\n" : " lower.on.top\r\n");
    clip_box("lower", lower);
    clip_box("upper", upper);
    draw(owner, "shown");
    InvalidateRect(lower, NULL, TRUE);
    UpdateWindow(lower);
    drain();
    draw(owner, "erased");
    dc = GetDC(lower);
    FillRect(dc, &whole, (HBRUSH)GetStockObject(4));
    ReleaseDC(lower, dc);
    draw(owner, "filled");
    RedrawWindow(lower, NULL, NULL, 0x0400u | 0x0001u | 0x0100u);
    drain();
    draw(owner, "framed");
}

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND owner;
    HWND lower;
    HWND upper;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("clipsib: start\r\n");
    wc.proc = (WNDPROC)DefWindowProcA;
    wc.instance = module;
    wc.background = (HBRUSH)6;
    wc.class_name = "SakeClipOwner";
    RegisterClassA(&wc);
    wc.background = (HBRUSH)14;
    wc.class_name = "SakeClipLower";
    RegisterClassA(&wc);
    wc.background = (HBRUSH)17;
    wc.class_name = "SakeClipUpper";
    RegisterClassA(&wc);
    owner = CreateWindowExA(0, "SakeClipOwner", "owner", 0x00CF0000u, 40, 40, 320, 240, NULL, NULL, module, NULL);
    ShowWindow(owner, 5);
    drain();
    on_screen = 1;
    /* 子は並びの下に足されるので、先に作った方が上になる。 */
    upper = make("SakeClipUpper", owner, 0x04000000u, 50, 30, 80, 50);
    lower = make("SakeClipLower", owner, 0x04000000u, 10, 10, 80, 50);
    drain();
    scenes(owner, lower, upper, "clip");
    ShowWindow(lower, 0);
    ShowWindow(upper, 0);
    drain();
    upper = make("SakeClipUpper", owner, 0x04000000u, 50, 30, 80, 50);
    lower = make("SakeClipLower", owner, 0, 10, 10, 80, 50);
    drain();
    scenes(owner, lower, upper, "plain");
    put("clipsib: end\r\n");
    ExitProcess(42);
}
