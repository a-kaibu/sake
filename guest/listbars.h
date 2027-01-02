/*
 * 画面に出した SysListView32 のスクロールバーを問うゲストが共に使う、状態と窓の画素の書き方。
 */
#include "listshow.h"

typedef struct {
    UINT size;
    UINT mask;
    int min;
    int max;
    UINT page;
    int position;
    int track;
} Scroll;

IMPORT BOOL WINAPI GetScrollInfo(HWND hwnd, int bar, Scroll *info);
IMPORT BOOL WINAPI GetUpdateRect(HWND hwnd, RECT *rect, BOOL erase);
IMPORT int WINAPI GetUpdateRgn(HWND hwnd, HGDIOBJ region, BOOL erase);
IMPORT HGDIOBJ WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT DWORD WINAPI GetRegionData(HGDIOBJ region, DWORD size, void *data);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT int WINAPI MapWindowPoints(HWND from, HWND to, void *points, UINT count);

/* 更新の領域の長方形の並び。 */
static void update_rects(HWND list) {
    static int data[8 + 64 * 4];
    HGDIOBJ region = CreateRectRgn(0, 0, 0, 0);
    int index;
    GetUpdateRgn(list, region, 0);
    GetRegionData(region, sizeof data, data);
    for (index = 0; index < data[2] && index < 64; index++) {
        number(" rect=", data[8 + index * 4]);
        number(",", data[9 + index * 4]);
        number(",", data[10 + index * 4]);
        number(",", data[11 + index * 4]);
    }
    DeleteObject(region);
}

static void state(const char *label, HWND list) {
    Scroll info = {sizeof info, 0x17u, 0, 0, 0, 0, 0};
    RECT client;
    RECT update = {0, 0, 0, 0};
    put(label);
    number(" style=", (int)GetWindowLongA(list, -16));
    GetClientRect(list, &client);
    number(" client=", (int)client.right);
    number(",", (int)client.bottom);
    number(" scroll=", (int)GetScrollInfo(list, 1, &info));
    number(" min=", info.min);
    number(" max=", info.max);
    number(" page=", (int)info.page);
    number(" pos=", info.position);
    number(" top=", (int)SendMessageA(list, LVM_FIRST + 39u, 0, 0));
    number(" perpage=", (int)SendMessageA(list, LVM_FIRST + 40u, 0, 0));
    number(" update=", GetUpdateRect(list, &update, 0));
    number(" rc=", (int)update.left);
    number(",", (int)update.top);
    number(",", (int)update.right);
    number(",", (int)update.bottom);
    update_rects(list);
    put("\r\n");
}

/* 非クライアントも含めた窓の画素。一覧の窓は親のクライアントの左上にあるので、枠と棒は親の DC から、中はクライアントの DC からその場所へ写す。 */
static void window_pixels(const char *label, HWND list) {
    RECT all;
    int origin[2] = {0, 0};
    HDC dc;
    HBRUSH back = CreateSolidBrush(0x00FF00FFu);
    int x;
    int y;
    all.left = 0;
    all.top = 0;
    all.right = WIDTH;
    all.bottom = HEIGHT;
    FillRect(canvas, &all, back);
    DeleteObject(back);
    dc = GetDC(GetParent(list));
    BitBlt(canvas, 0, 0, WIDTH, HEIGHT, dc, 0, 0, 0x00CC0020u);
    ReleaseDC(GetParent(list), dc);
    GetClientRect(list, &all);
    dc = GetDC(list);
    MapWindowPoints(list, GetParent(list), origin, 1);
    BitBlt(canvas, origin[0], origin[1], all.right, all.bottom, dc, 0, 0, 0x00CC0020u);
    ReleaseDC(list, dc);
    GdiFlush();
    put(label);
    put(" window:\r\n");
    for (y = 0; y < HEIGHT; y++) {
        x = 0;
        while (x < WIDTH) {
            DWORD color = shot[y * WIDTH + x] & 0x00FFFFFFu;
            int count = 0;
            while (x + count < WIDTH && (shot[y * WIDTH + x + count] & 0x00FFFFFFu) == color) {
                count++;
            }
            put(" ");
            put_hex(color);
            number(":", count);
            x += count;
        }
        put("\r\n");
    }
}

static void step(const char *label, HWND list) {
    state(label, list);
    UpdateWindow(list);
    state("painted", list);
    window_pixels(label, list);
}
