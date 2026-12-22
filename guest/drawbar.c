/*
 * 見えるメニューの行と題名の欄のあるポップアップ (guest/trialpop.h) の DrawMenuBar を問う縦断シナリオ (user32)。体験版 4025 の初めての
 * 起動は、画面の大きさを替えずに窓を見せ、サブメニューの項目を灰色にしてから DrawMenuBar を呼ぶ。同じ順に、溜まったメッセージを
 * 取り出す前と後に呼ぶ。後のものの前にクライアントへ置いた画素が残るかも書く。
 */
#define SHOWLOG_REGIONS
#include "trialpop.h"
#include "paint.h"

IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);
IMPORT BOOL WINAPI EnableMenuItem(HMENU menu, UINT item, UINT flags);

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("drawbar: start\r\n");
    open_popup();
    call("hidden");
    done("hidden", (DWORD)DrawMenuBar(window));
    call("hide");
    done("hide", (DWORD)ShowWindow(window, SW_HIDE));
    call("show");
    done("show", (DWORD)ShowWindow(window, SW_SHOW));
    call("focus");
    done("focus", (DWORD)(SetFocus(window) == window));
    call("gray");
    done("gray", (DWORD)EnableMenuItem(text_menu, 40002, 1));
    call("bar");
    done("bar", (DWORD)DrawMenuBar(window));
    pump();
    dc = GetDC(window);
    SetPixel(dc, 20, 20, 0x00204060u);
    ReleaseDC(window, dc);
    call("bar.again");
    done("bar.again", (DWORD)DrawMenuBar(window));
    dc = GetDC(window);
    put_value("pixel", GetPixel(dc, 20, 20));
    put("\r\n");
    ReleaseDC(window, dc);
    pump();
    /* 体験版 4025 は、得た DC を返さないまま枠を描き直し、その DC で描き続ける。 */
    dc = GetDC(window);
    SetPixel(dc, 30, 20, 0x00604020u);
    call("bar.held");
    done("bar.held", (DWORD)DrawMenuBar(window));
    SetPixel(dc, 40, 20, 0x00402060u);
    put_value("held before", GetPixel(dc, 30, 20));
    put_value(" after", GetPixel(dc, 40, 20));
    put("\r\n");
    ReleaseDC(window, dc);
    pump();
    put("drawbar: end\r\n");
    ExitProcess(42);
}
