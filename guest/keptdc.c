/*
 * 返さずに持ち続けた DC への描画の縦断シナリオ (体験版 0e23・f5b8 の ANIM のエンジンと同じ使い方):
 *
 * - 他の窓に隠れないように、意味の無い Shift で最後の入力を受けたプロセスになってから、窓を前面にする (guest/gui.c と同じ)。
 * - 見えるポップアップの DC を一度だけ GetDC で得て、返さないまま、三度に分けて描いては Sleep で待つ
 *   (全体の塗り、メモリの DC からの BitBlt、右下の塗り)。
 * - その後、画面の DC (GetDC(NULL)) から、ウィンドウのある場所の色を読む。
 *
 * Windows 実機は、DC を返していなくても描いた色が画面に出る。sake は画面の DC の画素を読めないので、
 * crates/sake/tests/keptdc.rs が、ホストへ見せた画面の色をこの golden と比べる。
 */
#include "out.h"
#include "input.h"
#include "paint.h"

#define LEFT 120
#define TOP 90
#define SIZE 80
#define TILE 32

IMPORT void WINAPI Sleep(DWORD ms);

static LRESULT WINAPI proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void fill(HDC dc, int x, int y, int side, COLORREF color) {
    HBRUSH brush = CreateSolidBrush(color);
    RECT rect;
    rect.left = x;
    rect.top = y;
    rect.right = x + side;
    rect.bottom = y + side;
    FillRect(dc, &rect, brush);
    DeleteObject(brush);
}

/* 32 ビットの DIB を選んだメモリの DC を一色に塗り、(x, y) へ写す。 */
static void blit(HDC dc, int x, int y, COLORREF color) {
    DWORD info[11];
    LPVOID bits;
    HDC memory = CreateCompatibleDC(dc);
    HBITMAP bitmap;
    HANDLE before;
    DWORD i;
    for (i = 0; i < 11; i++) {
        info[i] = 0;
    }
    info[0] = 40;
    info[1] = TILE;
    info[2] = TILE;
    info[3] = 1u | (32u << 16);
    bitmap = CreateDIBSection(memory, info, 0, &bits, NULL, 0);
    before = SelectObject(memory, bitmap);
    fill(memory, 0, 0, TILE, color);
    line("blit", (DWORD)BitBlt(dc, x, y, TILE, TILE, memory, 0, 0, SRCCOPY));
    SelectObject(memory, before);
    DeleteObject(bitmap);
    DeleteDC(memory);
}

static void read(HDC screen, const char *name, int x, int y) {
    line(name, GetPixel(screen, LEFT + x, TOP + y));
}

void entry(void) {
    WNDCLASSA wc;
    HWND window;
    HDC kept;
    HDC screen;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("keptdc: start\r\n");
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeKeptDc";
    line("class", RegisterClassA(&wc) != 0);
    line("input", take_last_input());
    window = CreateWindowExA(0, "SakeKeptDc", "keptdc", WS_POPUP, LEFT, TOP, SIZE, SIZE, NULL, NULL, wc.instance, NULL);
    line("window", window != NULL);
    line("show", (DWORD)ShowWindow(window, SW_SHOW));
    line("foreground", (DWORD)SetForegroundWindow(window));
    line("foreground.self", GetForegroundWindow() == window);
    kept = GetDC(window);
    line("dc", kept != NULL);
    fill(kept, 0, 0, SIZE, RGB(0x20, 0x60, 0xA0));
    Sleep(300);
    blit(kept, 4, 4, RGB(0xC0, 0x30, 0x10));
    Sleep(300);
    fill(kept, 40, 40, SIZE - 40, RGB(0x11, 0xEE, 0x77));
    Sleep(300);
    put("drawn\r\n");
    screen = GetDC(NULL);
    read(screen, "screen.corner", 1, 1);
    read(screen, "screen.blit.first", 4, 4);
    read(screen, "screen.blit.last", 35, 35);
    read(screen, "screen.between", 37, 37);
    read(screen, "screen.fill.first", 40, 40);
    read(screen, "screen.fill.last", 79, 79);
    ReleaseDC(NULL, screen);
    line("release", (DWORD)ReleaseDC(window, kept));
    line("destroy", (DWORD)DestroyWindow(window));
    put("keptdc: exit\r\n");
    ExitProcess(42);
}
