/*
 * IDirectDraw7 の表示モード: SetDisplayMode・RestoreDisplayMode の規則を測る。
 *
 * 実機の表示を変えうるので、最後に現在と同じモード (2560×1440・32) を決めるだけに留め、
 * 直後に RestoreDisplayMode で戻す。エラーの経路は切り替わらない引数で測る。
 */
#include "out.h"
#include "ddraw.h"

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};

IMPORT HRESULT WINAPI DirectDrawCreateEx(GUID *, void **, const GUID *, void *);

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

void entry(void) {
    WNDCLASSA wc;
    HWND window;
    DD *dd7;
    HRESULT hr;
    DDSURFACEDESC2 mode;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeDdmode";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDdmode", "ddmode", WS_POPUP, 100, 100, 160, 120, NULL, NULL, GetModuleHandleA(NULL), NULL);
    line("window", window != NULL);

    dd7 = NULL;
    hr = DirectDrawCreateEx(NULL, (void **)&dd7, &IID_DD7, NULL);
    line("createex", (DWORD)hr);

    /* NORMAL の協調レベルでは */
    line("coop", (DWORD)dd7->vtbl->set_cooperative_level(dd7, window, 8));
    line("sdm-normal", (DWORD)dd7->vtbl->set_display_mode(dd7, 640, 480, 32, 0, 0));
    line("rdm-normal", (DWORD)dd7->vtbl->restore_display_mode(dd7));

    /* 排他レベルにして、まずエラーの経路 — 切り替わらないはずの引数 */
    line("coop-exc", (DWORD)dd7->vtbl->set_cooperative_level(dd7, window, 0x11));
    line("sdm-w0", (DWORD)dd7->vtbl->set_display_mode(dd7, 0, 480, 32, 0, 0));
    line("sdm-h0", (DWORD)dd7->vtbl->set_display_mode(dd7, 640, 0, 32, 0, 0));
    line("sdm-bpp0", (DWORD)dd7->vtbl->set_display_mode(dd7, 640, 480, 0, 0, 0));
    line("sdm-bpp12", (DWORD)dd7->vtbl->set_display_mode(dd7, 640, 480, 12, 0, 0));
    line("sdm-huge", (DWORD)dd7->vtbl->set_display_mode(dd7, 9999, 9999, 32, 0, 0));
    line("sdm-bogus", (DWORD)dd7->vtbl->set_display_mode(dd7, 641, 481, 32, 0, 0));

    /* 現在と同じモード — 実害なく切り替わるはず */
    line("sdm-same", (DWORD)dd7->vtbl->set_display_mode(dd7, 2560, 1440, 32, 0, 0));
    zero_bytes(&mode, sizeof mode);
    mode.size = sizeof mode;
    line("mode-after", (DWORD)dd7->vtbl->get_display_mode(dd7, &mode));
    put("mode-after=");
    put_hex(mode.width);
    put(",");
    put_hex(mode.height);
    put(",");
    put_hex(mode.format.bit_count);
    put("\r\n");

    /* flags つき — STANDARDVGAMODE (1) と未知のビット */
    line("sdm-flag1", (DWORD)dd7->vtbl->set_display_mode(dd7, 2560, 1440, 32, 0, 1));
    line("sdm-flagx", (DWORD)dd7->vtbl->set_display_mode(dd7, 2560, 1440, 32, 0, 0x8000));

    /* 戻す */
    line("rdm", (DWORD)dd7->vtbl->restore_display_mode(dd7));
    line("rdm2", (DWORD)dd7->vtbl->restore_display_mode(dd7));

    ExitProcess(42);
}
