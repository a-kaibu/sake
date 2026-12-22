/*
 * 画面の縦断シナリオ: SDL 1.2 (DIB の動画) の DIB_VideoInit がウィンドウを作った後に画面を調べる順と
 * 同じに gdi32 と user32 を呼ぶ。
 *
 * - DIB_SussScreenDepth: GetDC(NULL) の画面の DC に 1x1 の CreateCompatibleBitmap を作り、色の無い
 *   GetDIBits を二度呼んで BITMAPINFOHEADER と続く色の欄を書き、DeleteObject、ReleaseDC(NULL)。
 * - DIB_CheckGamma: ウィンドウの DC の GetDeviceGammaRamp。
 * - 画面の名を渡す EnumDisplaySettingsA とレジストリの設定 (体験版 4907)。
 * - 今の画面の EnumDisplaySettingsA (ENUM_CURRENT_SETTINGS) と、番号の順の全ての画面の設定。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "gdi.h"
#include "paint.h"

IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int cx, int cy);
IMPORT int WINAPI GetDIBits(HDC dc, HBITMAP bitmap, UINT start, UINT lines, LPVOID bits, void *info, UINT usage);
IMPORT BOOL WINAPI GetDeviceGammaRamp(HDC dc, LPVOID ramp);
IMPORT BOOL WINAPI EnumDisplaySettingsA(const char *device, DWORD mode, void *devmode);

#define CW_USEDEFAULT ((int)0x80000000)
#define WS_SDL 0x00CA0000u
#define CS_OWNDC 0x0020u
#define ENUM_CURRENT_SETTINGS 0xFFFFFFFFu
#define ENUM_REGISTRY_SETTINGS 0xFFFFFFFEu
#define MARK 1234u
/* DEVMODEA の大きさと、読む欄の位置。 */
#define DEVMODE_SIZE 156u
#define DM_SIZE 36u
#define DM_DRIVER_EXTRA 38u
#define DM_FIELDS 40u
#define DM_POSITION_X 44u
#define DM_POSITION_Y 48u
#define DM_ORIENTATION 52u
#define DM_FIXED_OUTPUT 56u
#define DM_BITS 104u
#define DM_WIDTH 108u
#define DM_HEIGHT 112u
#define DM_FLAGS 116u
#define DM_FREQUENCY 120u
/* 全ての画面の設定を書く数の上限。 */
#define MODES 400u

static BYTE devmode[DEVMODE_SIZE];

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static DWORD dword_at(const BYTE *bytes, DWORD offset) {
    return (DWORD)bytes[offset] | ((DWORD)bytes[offset + 1] << 8) | ((DWORD)bytes[offset + 2] << 16) | ((DWORD)bytes[offset + 3] << 24);
}

static DWORD word_at(const BYTE *bytes, DWORD offset) {
    return (DWORD)bytes[offset] | ((DWORD)bytes[offset + 1] << 8);
}

/* BITMAPINFOHEADER の 10 個の DWORD と続く 4 個の DWORD を書く。 */
static void put_info(const char *name, const DWORD *info) {
    DWORD i;
    put(name);
    for (i = 0; i < 14; i++) {
        put(" ");
        put_hex(info[i]);
    }
    put("\r\n");
}

static void clear_devmode(void) {
    DWORD i;
    for (i = 0; i < DEVMODE_SIZE; i++) {
        devmode[i] = 0;
    }
    devmode[DM_SIZE] = (BYTE)DEVMODE_SIZE;
}

static void put_mode(void) {
    put_value(" size", word_at(devmode, DM_SIZE));
    put_value(" extra", word_at(devmode, DM_DRIVER_EXTRA));
    put_value(" fields", dword_at(devmode, DM_FIELDS));
    put_value(" x", dword_at(devmode, DM_POSITION_X));
    put_value(" y", dword_at(devmode, DM_POSITION_Y));
    put_value(" orientation", dword_at(devmode, DM_ORIENTATION));
    put_value(" fixed", dword_at(devmode, DM_FIXED_OUTPUT));
    put_value(" bits", dword_at(devmode, DM_BITS));
    put_value(" width", dword_at(devmode, DM_WIDTH));
    put_value(" height", dword_at(devmode, DM_HEIGHT));
    put_value(" flags", dword_at(devmode, DM_FLAGS));
    put_value(" frequency", dword_at(devmode, DM_FREQUENCY));
}

static void suss_depth(void) {
    static DWORD info[10 + 256];
    HDC dc;
    HBITMAP bitmap;
    BITMAP object;
    DWORD i;
    for (i = 0; i < 10 + 256; i++) {
        info[i] = 0;
    }
    info[0] = sizeof(BITMAPINFOHEADER);
    dc = GetDC(NULL);
    line("screen", dc != NULL);
    bitmap = CreateCompatibleBitmap(dc, 1, 1);
    line("compatible", bitmap != NULL);
    line("object", (DWORD)GetObjectA(bitmap, sizeof object, &object));
    put_value("bitmap type", (DWORD)object.type);
    put_value(" width", (DWORD)object.width);
    put_value(" height", (DWORD)object.height);
    put_value(" width_bytes", (DWORD)object.width_bytes);
    put_value(" planes", object.planes);
    put_value(" bits_pixel", object.bits_pixel);
    put_value(" bits", (DWORD)object.bits);
    put("\r\n");
    SetLastError(MARK);
    line("dibits.first", (DWORD)GetDIBits(dc, bitmap, 0, 1, NULL, info, DIB_RGB_COLORS));
    line("dibits.first.error", GetLastError());
    put_info("info.first", info);
    SetLastError(MARK);
    line("dibits.second", (DWORD)GetDIBits(dc, bitmap, 0, 1, NULL, info, DIB_RGB_COLORS));
    line("dibits.second.error", GetLastError());
    put_info("info.second", info);
    line("delete", (DWORD)DeleteObject(bitmap));
    line("release", (DWORD)ReleaseDC(NULL, dc));
}

static void check_gamma(HWND window) {
    static WORD ramp[3 * 256];
    HDC dc = GetDC(window);
    DWORD identity = 1;
    DWORD i;
    for (i = 0; i < 3 * 256; i++) {
        ramp[i] = 0xCCCC;
    }
    SetLastError(MARK);
    line("gamma", (DWORD)GetDeviceGammaRamp(dc, ramp));
    line("gamma.error", GetLastError());
    for (i = 0; i < 3 * 256; i++) {
        if (ramp[i] != (WORD)((i % 256) * 257)) {
            identity = 0;
        }
    }
    line("gamma.identity", identity);
    put_value("gamma.ramp", ramp[0]);
    put_value(" ", ramp[1]);
    put_value(" ", ramp[128]);
    put_value(" ", ramp[255]);
    put_value(" ", ramp[256 + 128]);
    put_value(" ", ramp[512 + 255]);
    put("\r\n");
    line("gamma.release", (DWORD)ReleaseDC(window, dc));
}

/* 装置の名 device の、番号 index の画面の設定。 */
static void named(const char *name, const char *device, DWORD index) {
    clear_devmode();
    SetLastError(MARK);
    put(name);
    put_value("", (DWORD)EnumDisplaySettingsA(device, index, devmode));
    put_value(" error", GetLastError());
    put_mode();
    put("\r\n");
}

/* 画面の名を渡す形と、レジストリの設定 (体験版 4907 は GetAdapterIdentifier の DeviceName の設定をレジストリから読む)。 */
static void devices(void) {
    static const char DISPLAY[] = "\\\\.\\DISPLAY1";
    named("registry", NULL, ENUM_REGISTRY_SETTINGS);
    named("named.registry", DISPLAY, ENUM_REGISTRY_SETTINGS);
    named("named.current", DISPLAY, ENUM_CURRENT_SETTINGS);
    named("named.first", DISPLAY, 0);
    named("named.last", DISPLAY, 38);
    named("named.end", DISPLAY, 39);
    named("lower.current", "\\\\.\\display1", ENUM_CURRENT_SETTINGS);
    named("missing.current", "\\\\.\\DISPLAY9", ENUM_CURRENT_SETTINGS);
    named("missing.registry", "\\\\.\\DISPLAY9", ENUM_REGISTRY_SETTINGS);
    named("empty.current", "", ENUM_CURRENT_SETTINGS);
    named("monitor.current", "DISPLAY1", ENUM_CURRENT_SETTINGS);
}

static void modes(void) {
    DWORD i;
    clear_devmode();
    SetLastError(MARK);
    put_value("current", (DWORD)EnumDisplaySettingsA(NULL, ENUM_CURRENT_SETTINGS, devmode));
    put_value(" error", GetLastError());
    put_mode();
    put("\r\n");
    for (i = 0; i < MODES; i++) {
        BOOL found;
        clear_devmode();
        SetLastError(MARK);
        found = EnumDisplaySettingsA(NULL, i, devmode);
        if (!found) {
            put_value("mode.end", i);
            put_value(" error", GetLastError());
            put("\r\n");
            return;
        }
        put_value("mode", i);
        put_mode();
        put("\r\n");
    }
    put("mode.many\r\n");
}

void entry(void) {
    WNDCLASSA wc;
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("screen: start\r\n");
    wc.style = CS_OWNDC;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeScreen";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeScreen", "screen", WS_SDL, CW_USEDEFAULT, CW_USEDEFAULT, 0, 0, NULL, NULL, wc.instance, NULL);
    line("window", window != NULL);
    suss_depth();
    check_gamma(window);
    devices();
    modes();
    line("destroy", (DWORD)DestroyWindow(window));
    put("screen: exit\r\n");
    ExitProcess(42);
}
