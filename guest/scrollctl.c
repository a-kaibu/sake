/*
 * ウィンドウの上に置いた ScrollBar クラスの子の描き方と、SB_CTL の関数の答え (user32。Castle of the Winds のキャラクター作成画面)。
 *
 * 幅と高さと向きと範囲と位置の違う棒を並べて見せ、各棒の長方形の画素を行ごとに色と続く数で書く (前の行と同じなら =)。色の記号は
 * . = F0F0F0、# = 000000、W = FFFFFF、l = E3E3E3、s = A0A0A0、d = 696969、? の後は他の色。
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

#define WIDTH 320
#define HEIGHT 180

IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT BOOL WINAPI GetScrollRange(HWND hwnd, int bar, int *min, int *max);
typedef struct {
    DWORD type;
    unsigned short vk;
    unsigned short scan;
    DWORD flags;
    DWORD time;
    DWORD extra;
    DWORD union_rest[2];
} KEY_INPUT;

IMPORT UINT WINAPI SendInput(UINT count, const void *inputs, int size);

/* このプロセスが最後の入力を受けたことにする (Shift の押しと離し。Windows 実機はそうしないと SetForegroundWindow を拒む)。 */
static void take_last_input(void) {
    static KEY_INPUT inputs[2];
    inputs[0].type = 1;
    inputs[0].vk = 0x10;
    inputs[1].type = 1;
    inputs[1].vk = 0x10;
    inputs[1].flags = 2;
    SendInput(2, inputs, sizeof(KEY_INPUT));
}

typedef struct {
    int x;
    int y;
    int cx;
    int cy;
    DWORD style;
    int max;
    int pos;
} Item;

#define SB_CTL 2

static const Item ITEMS[] = {
    {10, 5, 17, 100, 0x50000001u, 100, 0},  {35, 5, 12, 100, 0x50000001u, 100, 50}, {55, 5, 25, 100, 0x50000001u, 100, 100},
    {90, 5, 17, 40, 0x50000001u, 100, 50},  {115, 5, 17, 24, 0x50000001u, 100, 50}, {140, 5, 17, 100, 0x50000001u, 0, 0},
    {165, 5, 17, 100, 0x58000001u, 100, 50}, {190, 5, 15, 75, 0x50010001u, 25, 10},  {215, 5, 40, 60, 0x50000001u, 10, 3},
    {10, 120, 150, 17, 0x50000000u, 100, 50}, {10, 145, 150, 10, 0x50000000u, 100, 25}, {10, 160, 40, 17, 0x50000000u, 100, 50},
    {180, 120, 100, 25, 0x58000000u, 100, 0},
};
#define COUNT (sizeof(ITEMS) / sizeof(ITEMS[0]))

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

/* 窓のクライアントの画素を写し、子の長方形を書く。 */
static void draw(HWND window, int index) {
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
    put_number("draw", (DWORD)index);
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
    static WNDCLASSA wc;
    static HWND bars[COUNT];
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND owner;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("scrollctl: start\r\n");
    wc.proc = DefWindowProcA;
    wc.instance = module;
    wc.background = (HBRUSH)6;
    wc.class_name = "SakeScrollCtl";
    RegisterClassA(&wc);
    owner = CreateWindowExA(0, "SakeScrollCtl", "owner", 0x80000000u, 40, 40, WIDTH, HEIGHT, NULL, NULL, module, NULL);
    for (i = 0; i < (int)COUNT; i++) {
        const Item *item = &ITEMS[i];
        int low = -1;
        int high = -1;
        bars[i] = CreateWindowExA(0, "SCROLLBAR", "", item->style, item->x, item->y, item->cx, item->cy, owner, (HMENU)(UINT)(10 + i), module, NULL);
        put_number("bar", (DWORD)i);
        put_number(" made", bars[i] != NULL);
        put_number(" code", (DWORD)SendMessageA(bars[i], 0x0087u, 0, 0));
        GetScrollRange(bars[i], SB_CTL, &low, &high);
        put_number(" min", (DWORD)low);
        put_number(" max", (DWORD)high);
        put_number(" pos", (DWORD)GetScrollPos(bars[i], SB_CTL));
        if (item->max != 0) {
            put_number(" range", (DWORD)SetScrollRange(bars[i], SB_CTL, 0, item->max, FALSE));
            put_number(" set", (DWORD)SetScrollPos(bars[i], SB_CTL, item->pos, TRUE));
            put_number(" got", (DWORD)GetScrollPos(bars[i], SB_CTL));
            put_number(" sbm", (DWORD)SendMessageA(bars[i], 0x00E1u, 0, 0));
        }
        put_number(" style", (DWORD)GetWindowLongA(bars[i], -16));
        put("\r\n");
    }
    take_last_input();
    ShowWindow(owner, 5);
    SetForegroundWindow(owner);
    UpdateWindow(owner);
    for (i = 0; i < (int)COUNT; i++) {
        UpdateWindow(bars[i]);
    }
    for (i = 0; i < (int)COUNT; i++) {
        draw(owner, i);
    }
    put("scrollctl: end\r\n");
    ExitProcess(42);
}
