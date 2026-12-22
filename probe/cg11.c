#include "dxbc.h"
#include "cg11.h"
IMPORT DWORD WINAPI D3DCompile(const void *, DWORD, const char *, const void *, const void *, const char *, const char *, DWORD, DWORD, void **, void **);
IMPORT const char *WINAPI GetCommandLineA(void);
#define CALL0(object, slot) (((DWORD(WINAPI **)(void *))(*(void **)(object)))[slot](object))
static char held[65536];
static DWORD kept;
static void flush(void) { DWORD w; WriteFile(out, held, kept, &w, NULL); kept = 0; }
static void putc_(char c) { if (kept == sizeof held) flush(); held[kept++] = c; }
static void text(const char *t) { while (*t != 0) putc_(*t++); }
static void number_(DWORD v) { char d[12]; int n = 0; do { d[n++] = (char)('0' + v % 10); v /= 10; } while (v != 0); while (n > 0) putc_(d[--n]); }
static void hexn(DWORD v, int n) { int i; for (i = 4 * n - 4; i >= 0; i -= 4) putc_("0123456789abcdef"[v >> i & 15]); }
void entry(void) {
    const char *line = GetCommandLineA(); DWORD i, j, first = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    while (*line != 0 && *line != ' ') line++;
    while (*line == ' ') line++;
    for (; *line >= '0' && *line <= '9'; line++) first = first * 10 + (DWORD)(*line - '0');
    for (i = first; i < sizeof ROWS / sizeof ROWS[0]; i++) {
        void *code = NULL, *errors = NULL; DWORD result;
        text("#"); number_(i); text(" "); flush();
        result = D3DCompile(ROWS[i].source, length(ROWS[i].source), "s", NULL, NULL, "main", ROWS[i].target, ROWS[i].flags, 0, &code, &errors);
        hexn(result, 8); text("|");
        if (errors != NULL) { const char *t = (const char *)CALL0(errors, 3); for (; *t != 0; t++) if (*t == '\n') text("\\n"); else putc_(*t); CALL0(errors, 2); }
        text("|");
        if (code != NULL) { const unsigned char *b = (const unsigned char *)CALL0(code, 3); DWORD n = CALL0(code, 4); for (j = 0; j < n; j++) hexn(b[j], 2); CALL0(code, 2); }
        text("|\n"); flush();
    }
    ExitProcess(42);
}
