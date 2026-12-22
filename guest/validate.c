/*
 * 更新の領域を減らす関数 (user32 の ValidateRect・ValidateRgn・InvalidateRgn・GetUpdateRect・GetUpdateRgn)。
 *
 * 見える WS_POPUP (100x80、手続きは WM_PAINT を数えるだけ) を一つ作り、領域を足して減らした後の GetUpdateRect と GetUpdateRgn の
 * 答えを書く。無いウィンドウと NULL のウィンドウも。
 */
#include "wintree.h"

IMPORT BOOL WINAPI ValidateRect(HWND hwnd, const RECT *rect);
IMPORT BOOL WINAPI ValidateRgn(HWND hwnd, HANDLE region);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT BOOL WINAPI InvalidateRgn(HWND hwnd, HANDLE region, BOOL erase);
IMPORT BOOL WINAPI GetUpdateRect(HWND hwnd, RECT *rect, BOOL erase);
IMPORT int WINAPI GetUpdateRgn(HWND hwnd, HANDLE region, BOOL erase);
IMPORT HANDLE WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT int WINAPI CombineRgn(HANDLE to, HANDLE left, HANDLE right, int mode);
IMPORT DWORD WINAPI GetRegionData(HANDLE region, DWORD size, void *data);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);

static HANDLE region;

static void answer(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static void state(HWND hwnd) {
    DWORD data[8 + 4 * 16];
    RECT rect = {-1, -1, -1, -1};
    DWORD count;
    DWORD i;
    SetLastError(MARK);
    answer("  update.rect", (DWORD)GetUpdateRect(hwnd, &rect, 0));
    put("  rect ");
    put_hex((DWORD)rect.left);
    put(" ");
    put_hex((DWORD)rect.top);
    put(" ");
    put_hex((DWORD)rect.right);
    put(" ");
    put_hex((DWORD)rect.bottom);
    put("\r\n");
    answer("  update.region", (DWORD)GetUpdateRgn(hwnd, region, 0));
    count = GetRegionData(region, sizeof data, data);
    put("  pieces");
    for (i = 8; i < count / 4; i++) {
        put(" ");
        put_hex(data[i]);
    }
    put("\r\n");
    SetLastError(MARK);
}

static void full(HWND hwnd) {
    InvalidateRect(hwnd, NULL, 0);
    SetLastError(MARK);
}

void entry(void) {
    static const RECT middle = {20, 20, 60, 50};
    static const RECT outside = {200, 200, 300, 300};
    static const RECT upside = {60, 50, 20, 20};
    static const RECT edge = {-10, -10, 30, 90};
    HANDLE shape;
    HANDLE part;
    HWND hwnd;
    MSG msg;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    plant();
    hwnd = planted(0, WS_POPUP, 300, 300, 100, 80, NULL);
    region = CreateRectRgn(0, 0, 0, 0);
    shape = CreateRectRgn(10, 10, 30, 30);
    part = CreateRectRgn(20, 20, 40, 40);
    CombineRgn(shape, shape, part, 2);
    put("validate: start\r\n");
    put("hidden\r\n");
    state(hwnd);
    answer("hidden.invalidate", (DWORD)InvalidateRgn(hwnd, shape, 1));
    state(hwnd);
    answer("hidden.validate", (DWORD)ValidateRect(hwnd, NULL));
    ShowWindow(hwnd, 5);
    while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
        if (msg.message == 0x0F) {
            break;
        }
    }
    ValidateRect(hwnd, NULL);
    SetLastError(MARK);
    put("empty\r\n");
    state(hwnd);
    answer("empty.validate", (DWORD)ValidateRect(hwnd, NULL));
    full(hwnd);
    put("full\r\n");
    state(hwnd);
    answer("middle", (DWORD)ValidateRect(hwnd, &middle));
    state(hwnd);
    full(hwnd);
    answer("outside", (DWORD)ValidateRect(hwnd, &outside));
    state(hwnd);
    answer("upside", (DWORD)ValidateRect(hwnd, &upside));
    state(hwnd);
    answer("edge", (DWORD)ValidateRect(hwnd, &edge));
    state(hwnd);
    answer("all", (DWORD)ValidateRect(hwnd, NULL));
    state(hwnd);
    answer("region.add", (DWORD)InvalidateRgn(hwnd, shape, 0));
    state(hwnd);
    answer("region.cut", (DWORD)ValidateRgn(hwnd, part));
    state(hwnd);
    answer("region.null_add", (DWORD)InvalidateRgn(hwnd, NULL, 0));
    state(hwnd);
    answer("region.null_cut", (DWORD)ValidateRgn(hwnd, NULL));
    state(hwnd);
    full(hwnd);
    answer("region.bad_cut", (DWORD)ValidateRgn(hwnd, (HANDLE)hwnd));
    state(hwnd);
    answer("region.bad_add", (DWORD)InvalidateRgn(hwnd, (HANDLE)hwnd, 0));
    state(hwnd);
    answer("region.bad_get", (DWORD)GetUpdateRgn(hwnd, (HANDLE)hwnd, 0));
    answer("region.null_get", (DWORD)GetUpdateRgn(hwnd, NULL, 0));
    answer("rect.null_get", (DWORD)GetUpdateRect(hwnd, NULL, 0));
    ValidateRect(hwnd, NULL);
    answer("rect.null_empty", (DWORD)GetUpdateRect(hwnd, NULL, 0));
    full(hwnd);
    answer("gone.rect", (DWORD)ValidateRect(tree[GONE], NULL));
    answer("gone.region", (DWORD)ValidateRgn(tree[GONE], NULL));
    answer("gone.add", (DWORD)InvalidateRgn(tree[GONE], shape, 0));
    answer("gone.get_rect", (DWORD)GetUpdateRect(tree[GONE], NULL, 0));
    answer("gone.get_region", (DWORD)GetUpdateRgn(tree[GONE], region, 0));
    answer("null.region", (DWORD)ValidateRgn(NULL, part));
    state(hwnd);
    answer("null.get_rect", (DWORD)GetUpdateRect(NULL, NULL, 0));
    answer("null.get_region", (DWORD)GetUpdateRgn(NULL, region, 0));
    put("validate: end\r\n");
    ExitProcess(42);
}
