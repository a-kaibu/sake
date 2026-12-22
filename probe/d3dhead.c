#include "dxbc.h"
#include "d3dhead.h"
IMPORT DWORD WINAPI D3DDisassemble(const void *, DWORD, DWORD, const char *, void **);
IMPORT const char *WINAPI GetCommandLineA(void);
#define CALL0(object, slot) (((DWORD(WINAPI **)(void *))(*(void **)(object)))[slot](object))
static DWORD box[4096];
static char held[4096];
static DWORD kept;
static void flush(void) { DWORD w; WriteFile(out, held, kept, &w, NULL); kept = 0; }
static void text(const char *t) { while (*t != 0) held[kept++] = *t++; }
static void number_(DWORD v) { char d[12]; int n = 0; do { d[n++] = (char)('0' + v % 10); v /= 10; } while (v != 0); while (n > 0) held[kept++] = d[--n]; }
static void hexw(DWORD v) { int i; for (i = 28; i >= 0; i -= 4) held[kept++] = "0123456789abcdef"[v >> i & 15]; }
void entry(void) {
    const char *line = GetCommandLineA(); DWORD i, first = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    while (*line != 0 && *line != ' ') line++;
    while (*line == ' ') line++;
    for (; *line >= '0' && *line <= '9'; line++) first = first * 10 + (DWORD)(*line - '0');
    for (i = first; i < sizeof AT / sizeof AT[0]; i++) {
        const DWORD *row = ROWS + AT[i]; DWORD n = row[7] / 4, j, result; void *blob = NULL;
        for (j = 0; j < n; j++) box[j] = row[1 + j];
        seal(box);
        text("#"); number_(i); text(" "); flush();
        result = D3DDisassemble(box, box[6], row[0], NULL, &blob);
        hexw(result); text("|");
        if (blob != NULL) { const char *t = (const char *)CALL0(blob, 3); DWORD len = CALL0(blob, 4), w; flush(); WriteFile(out, t, len, &w, NULL); CALL0(blob, 2); }
        text("|\n"); flush();
    }
    for (; i < sizeof AT / sizeof AT[0] + 12; i++) {
        static const char *const SAYS[3] = {"hi", "one\ntwo\r\n<b>", ""};
        const DWORD *row = ROWS + AT[sizeof AT / sizeof AT[0] - 1]; DWORD n = row[7] / 4, j, result, k = i - sizeof AT / sizeof AT[0]; void *blob = NULL;
        static const DWORD FL[4] = {0, 1, 0x40, 0x24};
        for (j = 0; j < n; j++) box[j] = row[1 + j];
        seal(box);
        text("#"); number_(i); text(" "); flush();
        result = D3DDisassemble(box, box[6], FL[k / 3], SAYS[k % 3], &blob);
        hexw(result); text("|");
        if (blob != NULL) { const char *t = (const char *)CALL0(blob, 3); DWORD len = CALL0(blob, 4), w; flush(); WriteFile(out, t, len, &w, NULL); CALL0(blob, 2); }
        text("|\n"); flush();
    }
    ExitProcess(42);
}
