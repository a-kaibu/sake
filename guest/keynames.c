/*
 * キーボードの配列の、文字からキー・キーの名前・配列の一覧の縦断シナリオ (user32 の MapVirtualKeyA・MapVirtualKeyW・
 * MapVirtualKeyExW・VkKeyScanA・VkKeyScanW・VkKeyScanExA・VkKeyScanExW・ToAscii・ToUnicodeEx・GetKeyNameTextA・
 * GetKeyNameTextW・GetKeyboardLayoutList・ActivateKeyboardLayout)。配列は米国の配列 (CI の実機)。
 *
 * - map.<種類>: MapVirtualKeyExW の 0 でない答え (符号は 0 から 0x1FF と、0xE000・0xE100 から 256 ずつ)。
 *   map.<種類>.others: MapVirtualKeyA・MapVirtualKeyW・MapVirtualKeyExA の答えが MapVirtualKeyExW と違う数。
 *   map.<種類>.failed: 最後のエラーを変えた符号の数と、最初と最後。
 * - scan.w・scan.a: 0xFFFF でない答えの「字:答え」。scan.*.others: Ex の答えが違う数。
 * - chars.<状態>: キーの状態ごとに、文字になる全ての仮想キーの「キー:文字」(状態は 1 Shift・2 Ctrl・4 Alt・8 Caps Lock
 *   の和)。chars.<状態>.others: ToAscii・ToAsciiEx・ToUnicodeEx が ToUnicode と違う数。
 * - name.<ビット>: 走査コードごとの名前 (ビットは 1 拡張キー・2 左右を区別しない印)。names.others: A と W が違う数。
 * - packet.*: VK_PACKET と離した印の、ToUnicodeEx と ToAscii の答え。
 * - text.*: 長さと答えと最後のエラー。
 * - list.*・activate.*: 配列の一覧と、配列の切り替え (activate.focus.*: 焦点のあるウィンドウへ届いたメッセージの数)。
 */
#include "out.h"

typedef unsigned int UINT;
typedef unsigned short WCHAR;
typedef unsigned short WORD;
typedef unsigned char BYTE;

IMPORT UINT WINAPI MapVirtualKeyA(UINT code, UINT type);
IMPORT UINT WINAPI MapVirtualKeyW(UINT code, UINT type);
IMPORT UINT WINAPI MapVirtualKeyExA(UINT code, UINT type, HANDLE layout);
IMPORT UINT WINAPI MapVirtualKeyExW(UINT code, UINT type, HANDLE layout);
IMPORT short WINAPI VkKeyScanA(char c);
IMPORT short WINAPI VkKeyScanW(WCHAR c);
IMPORT short WINAPI VkKeyScanExA(char c, HANDLE layout);
IMPORT short WINAPI VkKeyScanExW(WCHAR c, HANDLE layout);
IMPORT int WINAPI ToAscii(UINT vk, UINT scan, const BYTE *state, WORD *text, UINT flags);
IMPORT int WINAPI ToAsciiEx(UINT vk, UINT scan, const BYTE *state, WORD *text, UINT flags, HANDLE layout);
IMPORT int WINAPI ToUnicode(UINT vk, UINT scan, const BYTE *state, WCHAR *text, int len, UINT flags);
IMPORT int WINAPI ToUnicodeEx(UINT vk, UINT scan, const BYTE *state, WCHAR *text, int len, UINT flags, HANDLE layout);
IMPORT int WINAPI GetKeyNameTextA(LONG key, char *text, int size);
IMPORT int WINAPI GetKeyNameTextW(LONG key, WCHAR *text, int size);
IMPORT int WINAPI GetKeyboardLayoutList(int count, HANDLE *list);
IMPORT HANDLE WINAPI ActivateKeyboardLayout(HANDLE layout, UINT flags);
IMPORT HANDLE WINAPI GetKeyboardLayout(DWORD thread);

typedef struct {
    UINT style;
    LONG(WINAPI *procedure)(HANDLE window, UINT message, DWORD wparam, LONG lparam);
    int class_extra;
    int window_extra;
    HANDLE instance;
    HANDLE icon;
    HANDLE cursor;
    HANDLE background;
    const char *menu;
    const char *name;
} WNDCLASSA;
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);
IMPORT WORD WINAPI RegisterClassA(const WNDCLASSA *kind);
IMPORT HANDLE WINAPI CreateWindowExA(DWORD extended, const char *kind, const char *title, DWORD style, int x, int y, int width,
                                     int height, HANDLE parent, HANDLE menu, HANDLE instance, LPVOID data);
IMPORT LONG WINAPI DefWindowProcA(HANDLE window, UINT message, DWORD wparam, LONG lparam);
IMPORT HANDLE WINAPI SetFocus(HANDLE window);
IMPORT BOOL WINAPI DestroyWindow(HANDLE window);

#define MARK 1234u
#define VK_SHIFT 0x10u
#define VK_CONTROL 0x11u
#define VK_MENU 0x12u
#define VK_CAPITAL 0x14u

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

static void put_unit(DWORD value) {
    static const char digits[] = "0123456789abcdef";
    char text[5];
    int i;
    for (i = 0; i < 4; i++) {
        text[i] = digits[(value >> (12 - 4 * i)) & 0xFu];
    }
    text[4] = 0;
    put(text);
}

static void pair(DWORD key, DWORD value) {
    put_unit(key);
    put(":");
    put_unit(value);
    put(" ");
}

static void digit(DWORD value) {
    char text[2];
    text[0] = (char)('0' + value);
    text[1] = 0;
    put(text);
}

static void maps(void) {
    static const DWORD bases[4] = {0, 0x100, 0xE000, 0xE100};
    UINT type;
    for (type = 0; type < 7; type++) {
        DWORD others = 0;
        DWORD failed = 0;
        DWORD first = 0;
        DWORD last = 0;
        DWORD base;
        put("map.");
        digit(type);
        put("=");
        for (base = 0; base < 4; base++) {
            DWORD low;
            for (low = 0; low < 256; low++) {
                UINT code = bases[base] + low;
                UINT value;
                SetLastError(MARK);
                value = MapVirtualKeyExW(code, type, layout);
                if (GetLastError() != MARK) {
                    first = failed == 0 ? code : first;
                    last = code;
                    failed++;
                }
                if (value != 0) {
                    pair(code, value);
                    if (value > 0xFFFFu) {
                        put("high ");
                    }
                }
                others += MapVirtualKeyA(code, type) != value;
                others += MapVirtualKeyW(code, type) != value;
                others += MapVirtualKeyExA(code, type, layout) != value;
                others += MapVirtualKeyExW(code, type, NULL) != value;
            }
        }
        put("\r\n");
        line("map.others", others);
        line("map.failed", failed);
        line("map.failed.first", first);
        line("map.failed.last", last);
    }
    SetLastError(MARK);
    result("map.big", MapVirtualKeyW(0x10041u, 0));
    SetLastError(MARK);
    result("map.big_scan", MapVirtualKeyW(0x1001Eu, 1));
}

static void scans(void) {
    DWORD c;
    DWORD others = 0;
    put("scan.w=");
    SetLastError(MARK);
    for (c = 0; c < 0x10000u; c++) {
        DWORD value = (DWORD)VkKeyScanW((WCHAR)c) & 0xFFFFu;
        others += ((DWORD)VkKeyScanExW((WCHAR)c, layout) & 0xFFFFu) != value;
        others += ((DWORD)VkKeyScanExW((WCHAR)c, NULL) & 0xFFFFu) != value;
        if (value != 0xFFFFu) {
            pair(c, value);
        }
    }
    put("\r\n");
    result("scan.w.others", others);
    others = 0;
    put("scan.a=");
    SetLastError(MARK);
    for (c = 0; c < 0x100u; c++) {
        DWORD value = (DWORD)VkKeyScanA((char)c) & 0xFFFFu;
        others += ((DWORD)VkKeyScanExA((char)c, layout) & 0xFFFFu) != value;
        others += ((DWORD)VkKeyScanExA((char)c, NULL) & 0xFFFFu) != value;
        if (value != 0xFFFFu) {
            pair(c, value);
        }
    }
    put("\r\n");
    result("scan.a.others", others);
}

static void chars(void) {
    BYTE keys[256];
    DWORD state;
    DWORD i;
    for (i = 0; i < 256; i++) {
        keys[i] = 0;
    }
    for (state = 0; state < 16; state++) {
        DWORD others = 0;
        DWORD vk;
        keys[VK_SHIFT] = (state & 1u) != 0 ? 0x80 : 0;
        keys[VK_CONTROL] = (state & 2u) != 0 ? 0x80 : 0;
        keys[VK_MENU] = (state & 4u) != 0 ? 0x80 : 0;
        keys[VK_CAPITAL] = (state & 8u) != 0 ? 1 : 0;
        put("chars.");
        put_unit(state);
        put("=");
        SetLastError(MARK);
        for (vk = 0; vk < 256; vk++) {
            WCHAR wide[4] = {0xCCCC, 0xCCCC, 0xCCCC, 0xCCCC};
            WCHAR wide_ex[4] = {0xCCCC, 0xCCCC, 0xCCCC, 0xCCCC};
            WORD ascii = 0xCCCC;
            WORD ascii_ex = 0xCCCC;
            int got = ToUnicode(vk, 0, keys, wide, 4, 0);
            int got_ex = ToUnicodeEx(vk, 0, keys, wide_ex, 4, 0, layout);
            int narrow = ToAscii(vk, 0, keys, &ascii, 0);
            int narrow_ex = ToAsciiEx(vk, 0, keys, &ascii_ex, 0, layout);
            if (got != 0) {
                pair(vk, wide[0]);
                if (got != 1) {
                    put("count ");
                }
            }
            others += got_ex != got || wide_ex[0] != wide[0] || wide_ex[1] != wide[1] || wide_ex[3] != wide[3];
            others += narrow != got || (got != 0 && ascii != (0xCC00u | wide[0]));
            others += narrow_ex != narrow || ascii_ex != ascii;
        }
        put("\r\n");
        result("chars.others", others);
    }
}

/* 文字を走査コードで運ぶ仮想キー (VK_PACKET) と、離した印のある走査コード。 */
static void packet(const char *name, UINT vk, UINT scan, BYTE ctrl, int len) {
    BYTE keys[256];
    WCHAR wide[4] = {0xCCCC, 0xCCCC, 0xCCCC, 0xCCCC};
    WORD ascii = 0xCCCC;
    DWORD i;
    for (i = 0; i < 256; i++) {
        keys[i] = 0;
    }
    keys[VK_CONTROL] = ctrl;
    put("packet.");
    put(name);
    SetLastError(MARK);
    result(".wide", (DWORD)ToUnicodeEx(vk, scan, keys, wide, len, 0, layout));
    put("packet.");
    put(name);
    put(".text=");
    for (i = 0; i < 4; i++) {
        put_unit(wide[i]);
        put(" ");
    }
    put("\r\npacket.");
    put(name);
    SetLastError(MARK);
    result(".narrow", (DWORD)ToAscii(vk, scan, keys, &ascii, 0));
    put("packet.");
    put(name);
    line(".ascii", ascii);
}

static void names(void) {
    DWORD bits;
    DWORD others = 0;
    for (bits = 0; bits < 4; bits++) {
        DWORD scan;
        for (scan = 0; scan < 256; scan++) {
            char text[64];
            WCHAR wide[64];
            LONG key = (LONG)(scan << 16 | (bits & 1u) << 24 | (bits & 2u) << 24);
            int got;
            int got_wide;
            int i;
            text[0] = 0;
            wide[0] = 0;
            SetLastError(MARK);
            got = GetKeyNameTextA(key, text, 64);
            if (got != 0) {
                put("name.");
                digit(bits);
                put(".");
                put_unit(scan);
                put("=");
                put(text);
                result(" length", (DWORD)got);
            }
            got_wide = GetKeyNameTextW(key, wide, 64);
            others += got != got_wide;
            for (i = 0; i <= got_wide; i++) {
                others += (WCHAR)(BYTE)text[i] != wide[i];
            }
        }
    }
    line("names.others", others);
}

static void sized(const char *name, LONG key, int size) {
    char text[8];
    WCHAR wide[8];
    int i;
    int got;
    for (i = 0; i < 8; i++) {
        text[i] = 'x';
        wide[i] = 'x';
    }
    put("text.");
    put(name);
    SetLastError(MARK);
    got = GetKeyNameTextA(key, text, size);
    put(".a:");
    for (i = 0; i < 8; i++) {
        put_unit((BYTE)text[i]);
        put(" ");
    }
    result("got", (DWORD)got);
    put("text.");
    put(name);
    SetLastError(MARK);
    got = GetKeyNameTextW(key, wide, size);
    put(".w:");
    for (i = 0; i < 8; i++) {
        put_unit(wide[i]);
        put(" ");
    }
    result("got", (DWORD)got);
}

/* 配列を切り替えるときに、焦点のある隠れたウィンドウへ届くメッセージ。 */
static DWORD received;

static LONG WINAPI procedure(HANDLE window, UINT message, DWORD wparam, LONG lparam) {
    if (received != 0xFFFFFFFFu) {
        received++;
        line("activate.message", message);
        line("activate.wparam", wparam);
        line("activate.lparam", (DWORD)lparam);
    }
    return DefWindowProcA(window, message, wparam, lparam);
}

static void focused(void) {
    static WNDCLASSA kind;
    HANDLE window;
    received = 0xFFFFFFFFu;
    kind.procedure = procedure;
    kind.instance = GetModuleHandleA(NULL);
    kind.name = "keynames";
    RegisterClassA(&kind);
    window = CreateWindowExA(0, "keynames", "keynames", 0x80000000u, 0, 0, 10, 10, NULL, NULL, kind.instance, NULL);
    SetFocus(window);
    received = 0;
    line("activate.focus.same", (DWORD)ActivateKeyboardLayout(layout, 0));
    line("activate.focus.process", (DWORD)ActivateKeyboardLayout(layout, 0x100));
    line("activate.focus.reset", (DWORD)ActivateKeyboardLayout(layout, 0x40000000u));
    line("activate.focus.received", received);
    received = 0xFFFFFFFFu;
    DestroyWindow(window);
}

static void layouts(void) {
    HANDLE list[8];
    int count;
    int i;
    SetLastError(MARK);
    count = GetKeyboardLayoutList(0, NULL);
    result("list.count", (DWORD)count);
    for (i = 0; i < 8; i++) {
        list[i] = (HANDLE)0x5A5Au;
    }
    SetLastError(MARK);
    result("list.all", (DWORD)GetKeyboardLayoutList(8, list));
    for (i = 0; i < count + 1 && i < 8; i++) {
        line("list.item", (DWORD)list[i]);
    }
    list[0] = (HANDLE)0x5A5Au;
    SetLastError(MARK);
    result("list.zero", (DWORD)GetKeyboardLayoutList(0, list));
    line("list.zero.item", (DWORD)list[0]);
    SetLastError(MARK);
    result("list.one", (DWORD)GetKeyboardLayoutList(1, list));
    line("list.one.item", (DWORD)list[0]);
    SetLastError(MARK);
    result("activate.same", (DWORD)ActivateKeyboardLayout(layout, 0));
    SetLastError(MARK);
    result("activate.next", (DWORD)ActivateKeyboardLayout((HANDLE)1u, 0));
    SetLastError(MARK);
    result("activate.prev", (DWORD)ActivateKeyboardLayout((HANDLE)0u, 0));
    SetLastError(MARK);
    result("activate.reorder", (DWORD)ActivateKeyboardLayout(layout, 8));
    SetLastError(MARK);
    result("activate.process", (DWORD)ActivateKeyboardLayout(layout, 0x100));
    SetLastError(MARK);
    result("activate.unknown", (DWORD)ActivateKeyboardLayout((HANDLE)0x12345678u, 0));
    SetLastError(MARK);
    result("activate.flags", (DWORD)ActivateKeyboardLayout(layout, 0x40000000u));
    SetLastError(MARK);
    result("activate.short", (DWORD)ActivateKeyboardLayout((HANDLE)0x0409u, 0));
    line("layout.after", (DWORD)GetKeyboardLayout(0));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    layout = GetKeyboardLayout(0);
    line("layout", (DWORD)layout);
    maps();
    scans();
    chars();
    names();
    sized("a.eight", 0x001E0000, 8);
    sized("ctrl.eight", 0x001D0000, 8);
    sized("ctrl.five", 0x001D0000, 5);
    sized("ctrl.four", 0x001D0000, 4);
    sized("ctrl.three", 0x001D0000, 3);
    sized("ctrl.two", 0x001D0000, 2);
    sized("ctrl.one", 0x001D0000, 1);
    sized("ctrl.zero", 0x001D0000, 0);
    sized("ctrl.minus", 0x001D0000, -1);
    sized("ctrl.least", 0x001D0000, (int)0x80000000u);
    sized("nothing", 0x00780000, 8);
    sized("nothing.one", 0x00780000, 1);
    sized("nothing.zero", 0x00780000, 0);
    sized("nothing.minus", 0x00780000, -1);
    sized("low", 0x001E1234, 8);
    sized("high", (LONG)0xC01E0001u, 8);
    packet("kana", 0xE7, 0x3042, 0, 4);
    packet("a", 0xE7, 0x0061, 0, 4);
    packet("accent", 0xE7, 0x00E9, 0, 4);
    packet("up", 0xE7, 0x8061, 0, 4);
    packet("wide", 0xE7, 0x10061, 0, 4);
    packet("ctrl", 0xE7, 0x0061, 0x80, 4);
    packet("one", 0xE7, 0x0061, 0, 1);
    packet("a.up", 'A', 0x801E, 0, 4);
    packet("a.one", 'A', 0x001E, 0, 1);
    packet("dead.scan", 'A', 0x3042, 0, 4);
    layouts();
    focused();
    ExitProcess(42);
}
