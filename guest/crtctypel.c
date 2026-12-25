/*
 * 単位は 0 から 0x17F の全てと、その先の 0x101 おき (命令の数を抑える)。
 */
/*
 * msvcrt.dll の _isctype_l・_iswctype_l・_towlower_l・_towupper_l (NULL のロケール。"C") と、msvcrt.dll に無い名前。
 *
 * - 名前=0: GetProcAddress が見つけない。
 * - isctype: _isctype_l と _isctype の答えが違う数 (種類 1 から 0x100 の 1 ビットずつ、-1 から 255)。
 * - ctype: _iswctype_l と iswctype の答えが違う単位の数と始めの四つ (種類ごと)。
 * - lower・upper: _towlower_l と _towupper_l が変える単位の数と、その一部を `単位>答え` で。
 */
#include "row.h"
#include "crt.h"

typedef unsigned short WCHAR;
typedef void *HMODULE;
IMPORT int iswctype(WCHAR c, WCHAR mask);
IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE module, const char *name);

IMPORT int _isctype(int c, int mask);
IMPORT int _isctype_l(int c, int mask, void *locale);
IMPORT int _iswctype_l(WCHAR c, WCHAR mask, void *locale);
IMPORT WCHAR _towlower_l(WCHAR c, void *locale);
IMPORT WCHAR _towupper_l(WCHAR c, void *locale);

typedef WCHAR(__cdecl *Turn)(WCHAR c, void *locale);

static void found(HMODULE module, const char *name) {
    add_text(name);
    add('=');
    add(GetProcAddress(module, name) == NULL ? '0' : '1');
    finish();
}

static void kinds(WCHAR mask) {
    DWORD c;
    DWORD differences = 0;
    add_text("ctype.");
    add_number(mask);
    for (c = 0; c <= 0xFFFF; c += c < 0x180 ? 1 : 0x101) {
        if ((_iswctype_l((WCHAR)c, mask, NULL) != 0) != (iswctype((WCHAR)c, mask) != 0) || _iswctype_l((WCHAR)c, mask, NULL) != iswctype((WCHAR)c, mask)) {
            if (differences < 4) {
                add(' ');
                add_number(c);
            }
            differences++;
        }
    }
    add('=');
    add_number(differences);
    finish();
}

static void narrow_kinds(void) {
    int c;
    int mask;
    DWORD differences = 0;
    for (mask = 1; mask <= 0x103; mask <<= 1) {
        for (c = -1; c < 256; c++) {
            if (_isctype_l(c, mask, NULL) != _isctype(c, mask)) {
                differences++;
            }
        }
    }
    add_text("isctype=");
    add_number(differences);
    finish();
}

static void cases(const char *label, Turn turn) {
    DWORD c;
    DWORD changed = 0;
    add_text(label);
    for (c = 0; c <= 0xFFFF; c += c < 0x180 ? 1 : 0x101) {
        WCHAR got = turn((WCHAR)c, NULL);
        if (got != (WCHAR)c) {
            if (changed < 3 || (c >= 0x60 && c < 0x62) || c == 0xE0 || c == 0x3B1 || c == 0xFF41 || c == 0xFFFF) {
                add(' ');
                add_number(c);
                add('>');
                add_number(got);
            }
            changed++;
        }
    }
    add('=');
    add_number(changed);
    finish();
}

static void quickly(void) {
    static const WCHAR MASKS[] = {1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x103, 0x157, 0xFFFF};
    DWORD i;
    HMODULE msvcrt = LoadLibraryA("msvcrt.dll");
    /* msvcrt.dll が出さない名前。 */
    static const char *const ABSENT[] = {"_isblank_l", "_iswblank_l", "isblank", "iswblank", "_strtof_l", "_strftime_l", "_putc_nolock", "_fputwc_nolock", "nearbyint"};
    for (i = 0; i < sizeof ABSENT / sizeof ABSENT[0]; i++) {
        found(msvcrt, ABSENT[i]);
    }
    narrow_kinds();
    for (i = 0; i < sizeof MASKS / sizeof MASKS[0]; i++) {
        kinds(MASKS[i]);
    }
    cases("lower", _towlower_l);
    cases("upper", _towupper_l);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crtctypel: start\r\n");
    quickly();
    put("crtctypel: end\r\n");
    ExitProcess(42);
}
