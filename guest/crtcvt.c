#include "out.h"

int _fltused = 0;

/* msvcrt の _ecvt・_fcvt・_gcvt と _s の形。 */

IMPORT char *__cdecl _ecvt(double value, int count, int *decpt, int *sign);
IMPORT char *__cdecl _fcvt(double value, int places, int *decpt, int *sign);
IMPORT char *__cdecl _gcvt(double value, int precision, char *out);
IMPORT int __cdecl _ecvt_s(char *to, SIZE_T size, double value, int count, int *decpt, int *sign);
IMPORT int __cdecl _fcvt_s(char *to, SIZE_T size, double value, int places, int *decpt, int *sign);
IMPORT int __cdecl _gcvt_s(char *to, SIZE_T size, double value, int precision);
IMPORT int *__cdecl _errno(void);

static void shown(const char *name, const char *text, int a, int b) {
    put(name);
    put(" [");
    put(text);
    put("]\r\n");
    line("  decpt", (DWORD)a);
    line("  sign", (DWORD)b);
}

/* 値は bit の形で持つ (無限大と NaN も書ける)。 */
static const unsigned long long values[] = {
    0x0000000000000000ull, 0x8000000000000000ull, 0x3FF0000000000000ull, 0xBFF0000000000000ull, 0x3FE0000000000000ull,
    0x4004000000000000ull, 0x3FB999999999999Aull, 0x3F50624DD2F1A9FCull, 0x3F1A36E2EB1C432Dull, 0x40C81C8000000000ull,
    0x4023FFFFFFFFFFFFull, 0x4058FF5C28F5C28Full, 0x412E847E00000000ull, 0x4415AF1D78B58C40ull, 0x54B249AD2594C37Dull,
    0x2B2BFF2EE48E0530ull, 0x7FEFFFFFFFFFFFFFull, 0x0000000000000001ull, 0x7FF0000000000000ull, 0xFFF0000000000000ull,
    0x7FF8000000000000ull, 0x7FF0000000000001ull, 0xFFF8000000000000ull,
};
static const int counts[] = {-3, -1, 0, 1, 2, 3, 6, 15, 17, 20, 40};

#define COUNT(a) ((int)(sizeof(a) / sizeof((a)[0])))

void entry(void) {
    int v;
    int c;
    char room[400];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (v = 0; v < COUNT(values); v++) {
        union {
            unsigned long long bits;
            double value;
        } u;
        u.bits = values[v];
        line("value", (DWORD)v);
        for (c = 0; c < COUNT(counts); c++) {
            int decpt = 99;
            int sign = 99;
            const char *text = _ecvt(u.value, counts[c], &decpt, &sign);
            shown("ecvt", text, decpt, sign);
            text = _fcvt(u.value, counts[c], &decpt, &sign);
            shown("fcvt", text, decpt, sign);
            put("gcvt [");
            put(_gcvt(u.value, counts[c] < 1 ? 1 : counts[c], room));
            put("]\r\n");
        }
    }
    {
        int decpt = 99;
        int sign = 99;
        SIZE_T size;
        *_errno() = 0;
        for (size = 1; size <= 9; size++) {
            room[0] = 'x';
            line("ecvt_s", (DWORD)_ecvt_s(room, size, 3.25, 5, &decpt, &sign));
            shown("  ", room, decpt, sign);
            room[0] = 'x';
            line("fcvt_s", (DWORD)_fcvt_s(room, size, -123.456, 3, &decpt, &sign));
            shown("  ", room, decpt, sign);
            room[0] = 'x';
            line("gcvt_s", (DWORD)_gcvt_s(room, size, -0.000125, 5));
            shown("  ", room, 0, 0);
            line("  errno", (DWORD)*_errno());
            *_errno() = 0;
        }
        line("null ecvt", (DWORD)_ecvt_s(0, 8, 1.0, 2, &decpt, &sign));
        line("null dec", (DWORD)_fcvt_s(room, 8, 1.0, 2, 0, &sign));
        line("zero size", (DWORD)_gcvt_s(room, 0, 1.0, 2));
        line("errno", (DWORD)*_errno());
    }
    ExitProcess(42);
}
