/*
 * 画面からはみ出したウィンドウへ描く縦断シナリオ (user32・gdi32)。体験版 7766d75d7a10 は 1024x768 の画面の (-136, -7) に、クライアントが
 * 1280x720 の題名の欄のあるウィンドウを置き、GetDC の DC へ 1280x720 の絵を BitBlt で写す。体験版 113f61cb6437 も左と上へはみ出す。
 *
 * 題名の欄のあるウィンドウと枠の無いポップアップのそれぞれで、GetDC と BeginPaint の描ける所の箱、更新の矩形、写した後の画素 (画面の外は
 * CLR_INVALID) を書く。初めの絵は 0x00204060、BeginPaint の絵は 0x00406020。
 */
#include "proclog.h"
#include "paint.h"

#define SW_SHOW 5
#define WS_TITLED 0x82CA0000u
#define WS_BARE 0x82000000u

typedef struct {
    int left;
    int top;
} PLACE;

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT int WINAPI GetClipBox(HDC dc, RECT *box);

static HDC picture;
static HBRUSH fresh;

static LRESULT CALLBACK still(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    /* 描き直しは求められても描かない。 */
    if (msg == 0x000Fu) {
        PAINTSTRUCT paint;
        BeginPaint(hwnd, &paint);
        EndPaint(hwnd, &paint);
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 四隅と真ん中の画素。 */
static void corners(const char *name, HDC dc) {
    put(name);
    put_value(" lt", GetPixel(dc, 0, 0));
    put_value(" rt", GetPixel(dc, 1279, 0));
    put_value(" lb", GetPixel(dc, 0, 719));
    put_value(" rb", GetPixel(dc, 1279, 719));
    put_value(" mid", GetPixel(dc, 640, 360));
    put("\r\n");
}

static void box_of(const char *name, HDC dc) {
    RECT box;
    int kind = GetClipBox(dc, &box);
    put(name);
    put_value(" clip", (DWORD)kind);
    put_rect(" box", &box);
    put("\r\n");
}

static void look(const char *name, HWND window) {
    HDC dc = GetDC(window);
    box_of(name, dc);
    corners(name, dc);
    ReleaseDC(window, dc);
}

static void over(const char *title, DWORD style, PLACE outside, PLACE frame) {
    static const RECT whole = {0, 0, 1280, 720};
    PAINTSTRUCT paint;
    HWND window;
    HDC dc;
    put(title);
    put("\r\n");
    window = CreateWindowExA(0, "SakeOverScr", "over", style, outside.left, outside.top, 1280 + frame.left, 720 + frame.top, NULL, NULL,
                             GetModuleHandleA(NULL), NULL);
    ShowWindow(window, SW_SHOW);
    UpdateWindow(window);
    dc = GetDC(window);
    put_value("copied", (DWORD)BitBlt(dc, 0, 0, 1280, 720, picture, 0, 0, SRCCOPY));
    put("\r\n");
    ReleaseDC(window, dc);
    look("drawn", window);
    InvalidateRect(window, NULL, FALSE);
    dc = BeginPaint(window, &paint);
    put_rect("paint rect", &paint.paint);
    put("\r\n");
    box_of("paint", dc);
    FillRect(dc, &whole, fresh);
    EndPaint(window, &paint);
    look("painted", window);
    DestroyWindow(window);
}

void entry(void) {
    static const PLACE left_top = {-440, -149}, right = {-136, -7}, framed = {16, 39}, bare = {0, 0};
    WNDCLASSA wc;
    BITMAPINFOHEADER header;
    HDC screen;
    DWORD *pixels;
    LPVOID bits;
    unsigned int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("overscr: start\r\n");
    wc.style = 0;
    wc.proc = still;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeOverScr";
    RegisterClassA(&wc);
    header.size = sizeof header;
    header.width = 1280;
    header.height = -720;
    header.planes = 1;
    header.bit_count = 32;
    header.compression = BI_RGB;
    header.size_image = 0;
    header.x_per_meter = 0;
    header.y_per_meter = 0;
    header.clr_used = 0;
    header.clr_important = 0;
    screen = GetDC(NULL);
    picture = CreateCompatibleDC(screen);
    SelectObject(picture, CreateDIBSection(screen, &header, DIB_RGB_COLORS, &bits, NULL, 0));
    ReleaseDC(NULL, screen);
    pixels = (DWORD *)bits;
    for (i = 0; i < 1280 * 720; i++) {
        pixels[i] = 0x00204060u;
    }
    fresh = CreateSolidBrush(0x00406020u);
    over("titled right", WS_TITLED, right, framed);
    over("titled left top", WS_TITLED, left_top, framed);
    over("bare right", WS_BARE, right, bare);
    over("bare left top", WS_BARE, left_top, bare);
    put("overscr: end\r\n");
    ExitProcess(42);
}
