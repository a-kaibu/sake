/*
 * oleaut32 の 0 での商 (VarDiv・VarIdiv・VarMod) の答えを、左右の種類の組ごとに書く。32 ビットと x64 で同じ本文。
 */
#include "row.h"

typedef long HRESULT;

typedef struct {
    unsigned short type;
    unsigned short spare[3];
    unsigned long long value;
#ifdef _WIN64
    unsigned long long info;
#endif
} VARIANT;

IMPORT HRESULT WINAPI VarDiv(const VARIANT *left, const VARIANT *right, VARIANT *to);
IMPORT HRESULT WINAPI VarIdiv(const VARIANT *left, const VARIANT *right, VARIANT *to);
IMPORT HRESULT WINAPI VarMod(const VARIANT *left, const VARIANT *right, VARIANT *to);

typedef struct {
    const char *name;
    unsigned short type;
    unsigned long long value;
} Sample;

static const Sample SAMPLES[] = {
    {"empty", 0, 0}, {"i2.0", 2, 0}, {"i2.3", 2, 3}, {"i4.0", 3, 0}, {"i4.7", 3, 7}, {"ui1.0", 17, 0}, {"r4.0", 4, 0},
    {"r8.0", 5, 0}, {"r8.7", 5, 0x401C000000000000ull}, {"bool.0", 11, 0}, {"i8.0", 20, 0}, {"cy.0", 6, 0},
    {"date.0", 7, 0}, {"date.7", 7, 0x401C000000000000ull}, {"r4.7", 4, 0x40E00000}, {"r8.neg0", 5, 0x8000000000000000ull},
};
#define SAMPLE_COUNT (sizeof SAMPLES / sizeof SAMPLES[0])

static void make(VARIANT *value, const Sample *sample) {
    unsigned char *bytes = (unsigned char *)value;
    DWORD i;
    for (i = 0; i < sizeof(*value); i++) {
        bytes[i] = 0;
    }
    value->type = sample->type;
    value->value = sample->value;
}

static void divide(const char *name, DWORD operation, const Sample *left, const Sample *right) {
    VARIANT first, second, to;
    HRESULT got;
    DWORD error;
    make(&first, left);
    make(&second, right);
    make(&to, &SAMPLES[0]);
    add_text(name);
    add('.');
    add_text(left->name);
    add('.');
    add_text(right->name);
    SetLastError(MARK);
    got = operation == 0 ? VarDiv(&first, &second, &to) : operation == 1 ? VarIdiv(&first, &second, &to) : VarMod(&first, &second, &to);
    error = GetLastError();
    add('=');
    add_number((DWORD)got);
    add_error(error);
    add(' ');
    add_number(to.type);
    finish();
}

void entry(void) {
    DWORD left, right;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("vardivzero: start\r\n");
    for (left = 0; left < SAMPLE_COUNT; left++) {
        for (right = 0; right < SAMPLE_COUNT; right++) {
            divide("div", 0, &SAMPLES[left], &SAMPLES[right]);
            divide("idiv", 1, &SAMPLES[left], &SAMPLES[right]);
            divide("mod", 2, &SAMPLES[left], &SAMPLES[right]);
        }
    }
    put("vardivzero: end\r\n");
    ExitProcess(42);
}
