/*
 * キーボードの配列の縦断シナリオ (user32 の GetKeyboardLayout・GetKeyboardLayoutNameA・
 * LoadKeyboardLayoutA・GetKeyboardState・MapVirtualKeyExA・ToAsciiEx・ToUnicode):
 *
 * - 配列は米国の配列 (CI の実機): HKL と名前、米国の配列の読み込み。
 * - メッセージの列の無いスレッドのキーの状態 (切り替えのキーは機器で変わるので除き、0 でないキーを書く)。
 * - MapVirtualKeyExA の四つの種類を、仮想キー (0 から 255) と走査コード (0 から 127) の全てで
 *   書く (0 でない答えだけ、「値:答え」の並び)。
 * - ToAsciiEx・ToUnicode: Shift・Caps Lock・Ctrl・Ctrl と Alt の状態、文字にならないキー、離したキー、
 *   VK_OEM_102 と VK_OEM_5。
 *
 * - GetKeyboardType: 種類 0 から 3、負の種類、大きな種類。
 *
 * 各行の前に最後のエラーを 1234 にし、関数の値と最後のエラーを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned int UINT;
typedef unsigned short WCHAR;
typedef unsigned short WORD;
typedef unsigned char BYTE;
IMPORT HANDLE WINAPI GetKeyboardLayout(DWORD thread);
IMPORT BOOL WINAPI GetKeyboardLayoutNameA(char *name);
IMPORT HANDLE WINAPI LoadKeyboardLayoutA(const char *name, UINT flags);
IMPORT BOOL WINAPI GetKeyboardState(BYTE *state);
IMPORT UINT WINAPI MapVirtualKeyExA(UINT code, UINT type, HANDLE layout);
IMPORT int WINAPI ToAsciiEx(UINT vk, UINT scan, const BYTE *state, WORD *out, UINT flags, HANDLE layout);
IMPORT int WINAPI ToUnicode(UINT vk, UINT scan, const BYTE *state, WCHAR *out, int len, UINT flags);
IMPORT DWORD WINAPI GetCurrentThreadId(void);
IMPORT int WINAPI GetKeyboardType(int kind);

#define MARK 1234u
#define KLF_ACTIVATE 0x0001u
#define KLF_NOTELLSHELL 0x0080u
#define VK_SHIFT 0x10u
#define VK_CONTROL 0x11u
#define VK_MENU 0x12u
#define VK_CAPITAL 0x14u
#define VK_NUMLOCK 0x90u
#define VK_SCROLL 0x91u

static HANDLE layout;

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void put_byte(DWORD value) {
    static const char digits[] = "0123456789abcdef";
    char pair[3];
    pair[0] = digits[(value >> 4) & 0xFu];
    pair[1] = digits[value & 0xFu];
    pair[2] = 0;
    put(pair);
}

static void names(void) {
    char name[16];
    DWORD i;
    for (i = 0; i < sizeof name; i++) {
        name[i] = 'x';
    }
    SetLastError(MARK);
    layout = GetKeyboardLayout(0);
    result("layout", (DWORD)layout);
    SetLastError(MARK);
    result("layout.self", GetKeyboardLayout(GetCurrentThreadId()) == layout);
    SetLastError(MARK);
    result("name", (DWORD)GetKeyboardLayoutNameA(name));
    put("name.text=");
    put(name);
    put("\r\n");
    line("name.after", (DWORD)(BYTE)name[9]);
    SetLastError(MARK);
    result("load.us", LoadKeyboardLayoutA("00000409", KLF_NOTELLSHELL) == layout);
    SetLastError(MARK);
    result("load.activate", LoadKeyboardLayoutA("00000409", KLF_ACTIVATE) == layout);
}

static void state(void) {
    BYTE keys[256];
    DWORD i;
    for (i = 0; i < 256; i++) {
        keys[i] = 0xCC;
    }
    SetLastError(MARK);
    result("state", (DWORD)GetKeyboardState(keys));
    put("state.others=");
    for (i = 0; i < 256; i++) {
        /* Shift・Ctrl・Alt の下の桁は、前に動いたプログラムが受けた打鍵の数の偶奇なので、押されているかだけを見る。 */
        if ((i >= 0x10 && i <= 0x12) || (i >= 0xA0 && i <= 0xA5)) {
            keys[i] &= 0x80;
        }
        if (i != VK_CAPITAL && i != VK_NUMLOCK && i != VK_SCROLL && keys[i] != 0) {
            put_byte(i);
            put(":");
            put_byte(keys[i]);
            put(" ");
        }
    }
    put("\r\n");
}

static void sweep(const char *name, UINT type, UINT count) {
    UINT code;
    put(name);
    put("=");
    for (code = 0; code < count; code++) {
        UINT value = MapVirtualKeyExA(code, type, layout);
        if (value != 0) {
            put_byte(code);
            put(":");
            put_hex(value);
            put(" ");
        }
    }
    put("\r\n");
}

static void ascii(const char *name, UINT vk, UINT scan, BYTE shift, BYTE caps, BYTE ctrl, BYTE alt) {
    BYTE keys[256];
    WORD out = 0xCCCC;
    WCHAR wide[2];
    DWORD i;
    int got;
    for (i = 0; i < 256; i++) {
        keys[i] = 0;
    }
    keys[VK_SHIFT] = shift;
    keys[VK_CAPITAL] = caps;
    keys[VK_CONTROL] = ctrl;
    keys[VK_MENU] = alt;
    got = ToAsciiEx(vk, scan, keys, &out, 0, layout);
    put(name);
    put(" ascii=");
    put_hex((DWORD)got);
    put(" out=");
    put_hex(out);
    wide[0] = 0xCCCC;
    wide[1] = 0xCCCC;
    got = ToUnicode(vk, scan, keys, wide, 2, 0);
    put(" unicode=");
    put_hex((DWORD)got);
    put(" wide=");
    put_hex(wide[0]);
    put(",");
    put_hex(wide[1]);
    put("\r\n");
}

/* GetKeyboardType の種類 0 から 3 と、負の種類・大きな種類。 */
static void kinds(void) {
    static const char *const names[] = {"type.0", "type.1", "type.2", "type.3", "type.minus", "type.big"};
    static const int values[] = {0, 1, 2, 3, -1, 0x10000};
    int at;
    for (at = 0; at < 6; at++) {
        SetLastError(MARK);
        result(names[at], (DWORD)GetKeyboardType(values[at]));
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("keyboard: start\r\n");
    names();
    state();
    sweep("map.vk_to_scan", 0, 256);
    sweep("map.scan_to_vk", 1, 128);
    sweep("map.vk_to_char", 2, 256);
    sweep("map.scan_to_vk_ex", 3, 128);
    ascii("a", 'A', 0x1E, 0, 0, 0, 0);
    ascii("a.shift", 'A', 0x1E, 0x80, 0, 0, 0);
    ascii("a.caps", 'A', 0x1E, 0, 1, 0, 0);
    ascii("a.caps.shift", 'A', 0x1E, 0x80, 1, 0, 0);
    ascii("a.ctrl", 'A', 0x1E, 0, 0, 0x80, 0);
    ascii("a.ctrl.alt", 'A', 0x1E, 0, 0, 0x80, 0x80);
    ascii("a.up", 'A', 0x1E | 0x8000u, 0, 0, 0, 0);
    ascii("one.shift", '1', 0x02, 0x80, 0, 0, 0);
    ascii("minus.shift", 0xBD, 0x0C, 0x80, 0, 0, 0);
    ascii("return", 0x0D, 0x1C, 0, 0, 0, 0);
    ascii("space.ctrl", 0x20, 0x39, 0, 0, 0x80, 0);
    ascii("f1", 0x70, 0x3B, 0, 0, 0, 0);
    ascii("numpad5", 0x65, 0x4C, 0, 0, 0, 0);
    ascii("oem102", 0xE2, 0x56, 0, 0, 0, 0);
    ascii("oem102.shift", 0xE2, 0x56, 0x80, 0, 0, 0);
    ascii("oem102.ctrl", 0xE2, 0x56, 0, 0, 0x80, 0);
    ascii("oem5.ctrl", 0xDC, 0x2B, 0, 0, 0x80, 0);
    kinds();
    put("keyboard: exit\r\n");
    ExitProcess(42);
}
