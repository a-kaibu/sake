/*
 * 画面に出した SysListView32 が入りきらない項目を持つときのスクロールバーと、スクロールで描き直す所を問うゲスト
 * (7-Zip File Manager で項目の多いフォルダーを開いた後の順)。場面の作り方は `listshow.h`。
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

/* 非クライアントも含めた窓の画素。一覧は親のクライアントの左上にあるので、棒は親の DC から、中はクライアントの DC から写す。 */
static void window_pixels(const char *label, HWND list) {
    RECT all;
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
    BitBlt(canvas, 0, 0, all.right, all.bottom, dc, 0, 0, 0x00CC0020u);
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

static void run(void) {
    void *images;
    HGDIOBJ font;
    HWND parent = prepared(&images, &font);
    int flags = FOCUSED | CARET;
    HWND list = opened("scroll", parent, 0x46010241u, images, font, flags);
    int index;
    state("three", list);
    put("add\r\n");
    for (index = 3; index < 9; index++) {
        add(list, index, index & 1 ? "Odd" : "Even", "1", index & 1);
        state("inserted", list);
    }
    step("nine", list);
    put("ensure\r\n");
    number(" got=", (int)SendMessageA(list, LVM_FIRST + 19u, 8, 0));
    step("ensured", list);
    put("key home\r\n");
    SendMessageA(list, 0x0100u, 0x24u, 0);
    step("home", list);
    put("key pagedown\r\n");
    SendMessageA(list, 0x0100u, 0x22u, 0);
    step("pagedown", list);
    put("key down\r\n");
    SendMessageA(list, 0x0100u, 0x28u, 0);
    step("down", list);
    put("key end\r\n");
    SendMessageA(list, 0x0100u, 0x23u, 0);
    step("end", list);
    put("scroll\r\n");
    number(" got=", (int)SendMessageA(list, LVM_FIRST + 20u, 0, -16));
    step("scrolled", list);
    put("delete all\r\n");
    SendMessageA(list, LVM_FIRST + 9u, 0, 0);
    step("emptied", list);
    watching = 0;
    if (flags & FOCUSED) SetFocus(parent);
    DestroyWindow(list);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listscroll: start\r\n");
    run();
    put("listscroll: end\r\n");
    ExitProcess(42);
}
