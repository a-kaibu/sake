/*
 * 全画面のポップアップにした隠れたウィンドウ (guest/fullpop.h) を、溜まったメッセージを取り出さずに見せて描く縦断シナリオ
 * (user32・gdi32)。体験版 4025 と同じに、SetForegroundWindow・UpdateWindow・SetFocus の後、メニューの無いまま DrawMenuBar を呼び、
 * 溜まったメッセージを送り (題名の欄を除いたときに届く WM_DWMNCRENDERINGCHANGED (0) は見えてから)、画面からはみ出すウィンドウの
 * 全体 (806x606) へ 800x600 の絵を写す。
 */
#include "fullpop.h"
#include "paint.h"

IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);
IMPORT int WINAPI GetClipBox(HDC dc, RECT *box);

/* `dc` の描ける所の箱と、800x600 の絵をウィンドウの全体へ写した答え。 */
static void copy_out(const char *name, HDC dc, HDC picture) {
    RECT box;
    int kind;
    BOOL copied;
    SetLastError(MARK);
    kind = GetClipBox(dc, &box);
    put(name);
    put_value(" clip", (DWORD)kind);
    put_rect(" box", &box);
    copied = BitBlt(dc, 0, 0, 806, 606, picture, 0, 0, SRCCOPY);
    put_value(" copied", (DWORD)copied);
    put_value(" error", GetLastError());
    put_value(" corner", GetPixel(dc, 799, 599));
    put_value(" outside", GetPixel(dc, 800, 600));
    put("\r\n");
}

void entry(void) {
    BITMAPINFOHEADER header;
    PAINTSTRUCT paint;
    HDC dc;
    HDC picture;
    DWORD *pixels;
    LPVOID bits;
    unsigned int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fulldraw: start\r\n");
    go_full();
    call("show");
    done("show", (DWORD)ShowWindow(window, SW_SHOW));
    call("foreground");
    done("foreground", (DWORD)SetForegroundWindow(window));
    call("update");
    done("update", (DWORD)UpdateWindow(window));
    call("focus");
    done("focus", (DWORD)(SetFocus(window) == window));

    dc = GetDC(window);
    header.size = sizeof header;
    header.width = 800;
    header.height = -600;
    header.planes = 1;
    header.bit_count = 32;
    header.compression = BI_RGB;
    header.size_image = 0;
    header.x_per_meter = 0;
    header.y_per_meter = 0;
    header.clr_used = 0;
    header.clr_important = 0;
    picture = CreateCompatibleDC(dc);
    SelectObject(picture, CreateDIBSection(dc, &header, DIB_RGB_COLORS, &bits, NULL, 0));
    pixels = (DWORD *)bits;
    for (i = 0; i < 800 * 600; i++) {
        pixels[i] = 0x00204060u;
    }
    copy_out("dc", dc, picture);
    ReleaseDC(window, dc);

    call("bar");
    done("bar", (DWORD)DrawMenuBar(window));
    pump();
    call("bar.again");
    done("bar.again", (DWORD)DrawMenuBar(window));

    InvalidateRect(window, NULL, FALSE);
    call("begin");
    dc = BeginPaint(window, &paint);
    done("begin", dc != NULL);
    put_value("paint erase", (DWORD)paint.erase);
    put_rect(" rect", &paint.paint);
    put("\r\n");
    copy_out("paint", dc, picture);
    EndPaint(window, &paint);
    pump();
    put("fulldraw: end\r\n");
    ExitProcess(42);
}
