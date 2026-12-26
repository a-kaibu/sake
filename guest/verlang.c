/* 言語名の内容は表示言語で変わる。十分長い入れ物で取得した先頭部分と照合し、
 * 短い入れ物の戻り値、終端、範囲外への書き込みを分けて出す。 */
#define OUT_HELD 8192
#include "out.h"

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
typedef DWORD (WINAPI *NameA)(DWORD, char *, DWORD);
typedef DWORD (WINAPI *NameW)(DWORD, unsigned short *, DWORD);

static void reply(DWORD size, DWORD n, BOOL prefix, DWORD end, BOOL guard) {
    put_hex(size);
    put(" n=");
    put_hex(n);
    put(prefix ? " prefix" : " different");
    put(end == 0 ? " nul" : end == 1 ? " unchanged" : " other");
    put(guard ? " guard\r\n" : " outside\r\n");
}

static void measure(NameA a, NameW w, DWORD id) {
    char full_a[256], text[34];
    unsigned short full_w[256], wide[34];
    DWORD na = a(id, full_a, 256);
    DWORD nw = w(id, full_w, 256);
    line("id", id);
    line("full-a", na);
    line("full-w", nw);
    for (DWORD cap = 0; cap <= 32; ++cap) {
        for (DWORD i = 0; i < 34; ++i) {
            text[i] = 0x55;
            wide[i] = 0x5555;
        }
        DWORD n = a(id, text, cap);
        DWORD m = w(id, wide, cap);
        BOOL pa = n <= na && n < 34, pw = m <= nw && m < 34;
        BOOL ga = TRUE, gw = TRUE;
        for (DWORD i = 0; i < 34; ++i) {
            if (i < n && i < na && text[i] != full_a[i]) pa = FALSE;
            if (i < m && i < nw && wide[i] != full_w[i]) pw = FALSE;
            if (i >= cap && text[i] != 0x55) ga = FALSE;
            if (i >= cap && wide[i] != 0x5555) gw = FALSE;
        }
        put("A ");
        reply(cap, n, pa, n >= 34 ? 2 : text[n] == 0 ? 0 : text[n] == 0x55 ? 1 : 2, ga);
        put("W ");
        reply(cap, m, pw, m >= 34 ? 2 : wide[m] == 0 ? 0 : wide[m] == 0x5555 ? 1 : 2, gw);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("verlang\r\n");
    HANDLE module = GetModuleHandleA("kernel32.dll");
    NameA a = (NameA)GetProcAddress(module, "VerLanguageNameA");
    NameW w = (NameW)GetProcAddress(module, "VerLanguageNameW");
    if (a && w) {
        measure(a, w, 0x0411);
        measure(a, w, 0x0409);
    } else {
        put("missing export\r\n");
    }
    put("verlang: exit\r\n");
    put_held();
    ExitProcess(42);
}
