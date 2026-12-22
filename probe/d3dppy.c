/* 溜めた #pragma の行の長さの境目。 */
#include "d3dpre.h"
static char words[80000];
static DWORD at;
static void add(const char *w, DWORD n) { DWORD i; while (n--) for (i = 0; w[i]; i++) words[at++] = w[i]; }
static const char *const FORMS[][5] = {
    {"#pragma def(a, ", "x", "", "", ", 1,2,3,4)\nb"}, {"#pragma def(", "x", "", "", ", c0, 1,2,3,4)\nb"}, {"#pragma def(", "x", ",", "x", ", 1,2,3,4)\nb"},
    {"#pragma def(a, ", "x", "", "", ", 1.234567,2.345678,3.456789,-4.567891)\nb"}, {"#pragma def(abc, ", "x", "", "", ", 1,2,3,4)"},
    {"#pragma warning(disable:", "7 ", "", "", ")\nb"}, {"#pragma warning(disable:", "12345 ", "", "", ")\nb"}, {"", "#pragma warning(disable:7)\n", "", "", "b"},
    {"", "#pragma def(a, c0, 1,2,3,4)\n", "", "", "b"}, {"#pragma def(a, c0, 1,2,3,4)\n#pragma ruledisable \"", "x", "", "", "\"\nb"}, {"#pragma ruledisable \"", "x", "", "", "\"\n"},
};
static DWORD go(DWORD f, DWORD n, void **code, void **errors) {
    at = 0; add(FORMS[f][0], 1); add(FORMS[f][1], n); add(FORMS[f][2], 1); add(FORMS[f][3], n); add(FORMS[f][4], 1);
    *code = *errors = NULL; opens = 0;
    return D3DPreprocess(words, at, "C:\\n", NULL, NULL, code, errors);
}
void entry(void) {
    DWORD f, low, high, n; void *code, *errors;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (f = 0; f < SOME(FORMS); f++) {
        hex(f); flush();
        low = 3; high = f == 7 || f == 8 ? 2000 : 6000;
        if (go(f, high, &code, &errors) != 0) {
            while (high - low > 1) { n = (low + high) / 2; if (go(f, n, &code, &errors) != 0) high = n; else low = n; }
            say(" low"); hex(low); hex(go(f, low, &code, &errors)); reveal(" ", code); reveal(" ", errors);
        } else say(" same");
        say("\r\n high"); hex(high); hex(go(f, high, &code, &errors)); if (f != 7 && f != 8) reveal(" ", code); reveal(" ", errors); say("\r\n"); flush();
        hex(go(f, 3, &code, &errors)); reveal(" ", code); say("\r\n"); flush();
    }
    ExitProcess(42);
}
