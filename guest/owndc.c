/*
 * ウィンドウの持つ DC の縦断シナリオ (user32 の RegisterClassA の CS_OWNDC と GetDC・ReleaseDC・
 * BeginPaint・EndPaint):
 *
 * - CS_OWNDC のクラスの隠れたポップアップ: GetDC は放す前も後も同じ DC を返し、ReleaseDC は 1。
 *   選んだブラシと原点は ReleaseDC の後も残る。WM_PAINT の BeginPaint も同じ DC を返し、EndPaint の
 *   後の GetDC も同じ DC。
 * - 様式の無いクラスのポップアップ: 同時に持つ二つの GetDC の DC は違う。
 *
 * ハンドルは実行のたびに変わるので、等しいかどうかを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "input.h"
#include "paint.h"

#define CS_OWNDC 0x0020u

static HDC painted;
static DWORD painted_end;

static LRESULT WINAPI proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_PAINT) {
        PAINTSTRUCT paint;
        painted = BeginPaint(hwnd, &paint);
        painted_end = (DWORD)EndPaint(hwnd, &paint);
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void register_class(const char *name, UINT style) {
    WNDCLASSA wc;
    wc.style = style;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = name;
    line("class", RegisterClassA(&wc) != 0);
}

static HWND popup(const char *name) {
    return CreateWindowExA(0, name, "owndc", WS_POPUP, 10, 10, 40, 30, NULL, NULL, GetModuleHandleA(NULL), NULL);
}

static void own(void) {
    HWND window;
    HDC first;
    HDC dc;
    HBRUSH brush;
    POINT origin;
    register_class("SakeOwnDc", CS_OWNDC);
    window = popup("SakeOwnDc");
    line("own.window", window != NULL);
    first = GetDC(window);
    line("own.dc", first != NULL);
    dc = GetDC(window);
    line("own.again.same", dc == first);
    line("own.release", (DWORD)ReleaseDC(window, dc));
    line("own.release.second", (DWORD)ReleaseDC(window, first));
    dc = GetDC(window);
    line("own.after_release.same", dc == first);
    brush = CreateSolidBrush(RGB(0x10, 0x20, 0x30));
    SelectObject(dc, brush);
    SetViewportOrgEx(dc, 5, 7, NULL);
    line("own.release.selected", (DWORD)ReleaseDC(window, dc));
    dc = GetDC(window);
    line("own.brush.kept", SelectObject(dc, GetStockObject(WHITE_BRUSH)) == brush);
    origin.x = -1;
    origin.y = -1;
    SetViewportOrgEx(dc, 0, 0, &origin);
    line("own.origin.x", (DWORD)origin.x);
    line("own.origin.y", (DWORD)origin.y);
    ReleaseDC(window, dc);
    SendMessageA(window, WM_PAINT, 0, 0);
    line("own.paint.same", painted == first);
    line("own.paint.end", painted_end);
    dc = GetDC(window);
    line("own.after_paint.same", dc == first);
    ReleaseDC(window, dc);
    line("own.destroy", (DWORD)DestroyWindow(window));
    DeleteObject(brush);
}

static void plain(void) {
    HWND window;
    HDC first;
    HDC second;
    register_class("SakePlainDc", 0);
    window = popup("SakePlainDc");
    first = GetDC(window);
    second = GetDC(window);
    line("plain.dc", first != NULL && second != NULL);
    line("plain.distinct", first != second);
    line("plain.release.first", (DWORD)ReleaseDC(window, first));
    line("plain.release.second", (DWORD)ReleaseDC(window, second));
    line("plain.destroy", (DWORD)DestroyWindow(window));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("owndc: start\r\n");
    own();
    plain();
    put("owndc: exit\r\n");
    ExitProcess(42);
}
