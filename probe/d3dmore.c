#include "dxbc.h"
#include "d3dmore.h"
IMPORT DWORD WINAPI D3DDisassemble(const void *, DWORD, DWORD, const char *, void **);
IMPORT DWORD WINAPI D3DReflect(const void *, DWORD, const void *, void **);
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
        result = D3DDisassemble(box, box[6], row[0] & 0x7FFFFFFF, row[0] >> 31 ? "hello" : NULL, &blob);
        hexw(result); text("|");
        if (blob != NULL) { const char *t = (const char *)CALL0(blob, 3); DWORD len = CALL0(blob, 4), w; flush(); WriteFile(out, t, len, &w, NULL); CALL0(blob, 2); }
        text("|\n"); flush();
        {
            static const DWORD IID[4] = {0x8d536ca1, 0x49560cca, 0x697837a8, 0x84557563};
            void *shader = NULL, *part; DWORD r, desc[16]; 
            text("#"); number_(100000 + i); text(" 00000000|"); flush();
            r = D3DReflect(box, box[6], IID, &shader); hexw(r);
            if (r == 0) {
                part = ((void *(WINAPI *)(void *, DWORD))(*(void ***)shader)[4])(shader, 0);
                part = ((void *(WINAPI *)(void *, DWORD))(*(void ***)part)[1])(part, 0);
                part = ((void *(WINAPI *)(void *))(*(void ***)part)[1])(part);
                r = ((DWORD (WINAPI *)(void *, void *))(*(void ***)part)[0])(part, desc);
                if (r == 0) { text(" "); text(desc[7] == 0 ? "NULL" : (const char *)desc[7]); }
                CALL0(shader, 2);
            }
            text("|\n"); flush();
        }
    }
    for (i = 0; i < 12; i++) {
        const DWORD *row = ROWS; DWORD n = row[7] / 4, j, r; void *blob = (void *)1;
        for (j = 0; j < n; j++) box[j] = row[1 + j];
        seal(box);
        if (i == 1) box[1] ^= 1;
        if (i == 2) box[0] ^= 1;
        text("#"); number_(200000 + i); text(" 00000000|"); flush();
        r = D3DDisassemble(i == 3 ? NULL : (void *)box, i == 4 ? 0 : i == 5 ? box[6] - 1 : i == 6 ? 31 : i == 7 ? box[6] + 4 : box[6], i == 8 ? 8 : i == 9 ? 0x100 : i == 11 ? 8 : 0, NULL, i == 10 || i == 11 ? NULL : &blob);
        hexw(r); text(blob == NULL ? " null" : blob == (void *)1 ? " kept" : " made"); text("|\n"); flush();
    }
    ExitProcess(42);
}
