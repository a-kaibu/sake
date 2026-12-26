/*
 * SystemParametersInfoW の読む操作。guest/spi.c の呼び方を W 版にし、構造体の大きさを W 版のもの (NONCLIENTMETRICSW は
 * 504 と 500、LOGFONTW は 92、ICONMETRICSW は 108) にする。各行の前に最後のエラーを 1234 にする。
 */
#include "out.h"

IMPORT BOOL WINAPI SystemParametersInfoW(unsigned action, unsigned param, void *out, unsigned flags);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT int WINAPI GetKeyboardType(int which);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT int WINAPI LoadStringA(HANDLE instance, DWORD id, char *buffer, int size);
IMPORT HANDLE WINAPI GetDC(HANDLE hwnd);
IMPORT int WINAPI ReleaseDC(HANDLE hwnd, HANDLE dc);
IMPORT HANDLE WINAPI LoadIconA(HANDLE instance, LPCSTR name);

#define MARK 1234u
#define SIZE 520

static unsigned char buffer[SIZE];
/* fWinIni ("flags" の行だけ SPIF_UPDATEINIFILE | SPIF_SENDCHANGE)。 */
static unsigned flags_value;

/* 単純な値を読む操作 (BOOL・DWORD・int・RECT など)。 */
static const unsigned simple[] = {
    0x01, 0x03, 0x05, 0x0A, 0x0E, 0x10, 0x12, 0x16, 0x19, 0x1B, 0x23, 0x26, 0x30, 0x38, 0x44, 0x46, 0x4A, 0x4F, 0x50,
    0x53, 0x54, 0x59, 0x5C, 0x5E, 0x5F, 0x62, 0x64, 0x66, 0x68, 0x6A, 0x6C, 0x6E, 0x70, 0x72, 0x76, 0x78, 0x7A, 0x7C,
    0x1000, 0x1002, 0x1004, 0x1006, 0x1008, 0x100A, 0x100C, 0x100E, 0x1012, 0x1014, 0x1016, 0x1018, 0x101A, 0x101C,
    0x101E, 0x1020, 0x1022, 0x1024, 0x1026, 0x103E, 0x1040, 0x1042, 0x1048, 0x2000, 0x2002, 0x2004, 0x2006, 0x2008,
    0x200A, 0x200C, 0x200E, 0x2010, 0x2012,
};

static void call(const char *name, unsigned action, unsigned param, DWORD size_field, int with_buffer) {
    int i;
    int last = -1;
    BOOL got;
    for (i = 0; i < SIZE; i++) {
        buffer[i] = 0xEE;
    }
    if (size_field != 0xEEEEEEEEu) {
        buffer[0] = (unsigned char)size_field;
        buffer[1] = (unsigned char)(size_field >> 8);
        buffer[2] = (unsigned char)(size_field >> 16);
        buffer[3] = (unsigned char)(size_field >> 24);
    }
    SetLastError(MARK);
    got = SystemParametersInfoW(action, param, with_buffer ? buffer : NULL, flags_value);
    put(name);
    put(".");
    put_hex(action);
    put("=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    for (i = 0; i < SIZE; i++) {
        if (buffer[i] != 0xEE) {
            last = i;
        }
    }
    put(" words:");
    for (i = 0; i <= last; i += 4) {
        put(" ");
        put_hex((DWORD)buffer[i] | (DWORD)buffer[i + 1] << 8 | (DWORD)buffer[i + 2] << 16 | (DWORD)buffer[i + 3] << 24);
    }
    put("\r\n");
}

static void keys(unsigned get, unsigned set, unsigned size) {
    int i;
    call("keys.get", get, size, size, 1);
    SetLastError(MARK);
    put("keys.set.");
    put_hex(set);
    put("=");
    put_hex((DWORD)SystemParametersInfoW(set, size, buffer, 0));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    call("keys.again", get, size, size, 1);
    call("keys.param0", get, 0, size, 1);
    call("keys.param4", get, 4, size, 1);
    call("keys.size4", get, size, 4, 1);
    for (i = 0; i < SIZE; i++) {
        buffer[i] = 0;
    }
}

void entry(void) {
    unsigned i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    /* 吉里吉里2 と同じ user32 の関数を先に呼ぶ (資源は guest/spi.rc)。前置きの無いプロセスで最初の呼び出し (0x01・0x03) も
     * 最後のエラーを 0 にすることを前の実行で測った。 */
    GetKeyboardType(0);
    LoadStringA(GetModuleHandleA(NULL), 0xFF44, (char *)buffer, SIZE);
    GetSystemMetrics(0x4A);
    GetSystemMetrics(0x2A);
    ReleaseDC(NULL, GetDC(NULL));
    ReleaseDC(NULL, GetDC(NULL));
    LoadIconA(NULL, (LPCSTR)0x7F00);
    LoadStringA(GetModuleHandleA(NULL), 0xFF44, (char *)buffer, SIZE);
    GetSystemMetrics(0x4A);
    GetSystemMetrics(0x2A);
    call("first", 0x68, 0, 0xEEEEEEEEu, 1);
    for (i = 0; i < sizeof(simple) / sizeof(simple[0]); i++) {
        call("get", simple[i], 0, 0xEEEEEEEEu, 1);
    }
    call("null", 0x68, 0, 0xEEEEEEEEu, 0);
    call("param", 0x68, 4, 0xEEEEEEEEu, 1);
    call("nonclient.504", 0x29, 504, 504, 1);
    call("nonclient.500", 0x29, 500, 500, 1);
    call("nonclient.504.again", 0x29, 504, 504, 1);
    call("nonclient.param100", 0x29, 100, 504, 1);
    call("nonclient.size344", 0x29, 344, 344, 1);
    call("nonclient.size100", 0x29, 504, 100, 1);
    call("nonclient.param0", 0x29, 0, 500, 1);
    call("nonclient.size0", 0x29, 500, 0, 1);
    call("nonclient.null", 0x29, 500, 0xEEEEEEEEu, 0);
    call("iconfont.92", 0x1F, 92, 0xEEEEEEEEu, 1);
    call("iconfont.0", 0x1F, 0, 0xEEEEEEEEu, 1);
    call("iconmetrics", 0x2D, 108, 108, 1);
    call("minimized", 0x2B, 20, 20, 1);
    call("animation", 0x48, 8, 8, 1);
    flags_value = 3;
    call("flags", 0x68, 0, 0xEEEEEEEEu, 1);
    flags_value = 0;
    call("unknown", 0x7FFF, 0, 0xEEEEEEEEu, 1);
    /* 補助の鍵の設定 (固定キー・切り替えキー・フィルターキー) を読み、読んだ値のまま書き戻す。 */
    keys(0x3A, 0x3B, 8);
    keys(0x34, 0x35, 8);
    keys(0x32, 0x33, 24);
    put("spiw: exit\r\n");
    ExitProcess(42);
}
