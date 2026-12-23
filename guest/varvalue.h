/* 表の値から作る VARIANT と、計算の答えの書き方 (guest/varpair.h・guest/vardecs.c・guest/varkinds.c が使う)。 */
#ifndef SAKE_GUEST_VARVALUE_H
#define SAKE_GUEST_VARVALUE_H

#include "varchange.h"

typedef HRESULT(WINAPI *Compute)(VARIANT *left, VARIANT *right, VARIANT *result);

IMPORT HRESULT WINAPI VarAdd(VARIANT *left, VARIANT *right, VARIANT *result);
IMPORT HRESULT WINAPI VarSub(VARIANT *left, VARIANT *right, VARIANT *result);
IMPORT HRESULT WINAPI VarMul(VARIANT *left, VARIANT *right, VARIANT *result);
IMPORT HRESULT WINAPI VarDiv(VARIANT *left, VARIANT *right, VARIANT *result);
IMPORT HRESULT WINAPI VarIdiv(VARIANT *left, VARIANT *right, VARIANT *result);
IMPORT HRESULT WINAPI VarMod(VARIANT *left, VARIANT *right, VARIANT *result);
IMPORT HRESULT WINAPI VarNeg(VARIANT *value, VARIANT *result);

typedef struct {
    unsigned char type;
    unsigned char scale;
    unsigned char sign;
    DWORD top, high, low;
    const WCHAR *text;
} Sample;

static void sample(VARIANT *value, const Sample *from) {
    DWORD length = 0;
    VariantInit(value);
    value->type = from->type;
    if (from->text != NULL) {
        while (from->text[length] != 0) {
            length++;
        }
        value->data[0] = (DWORD)SysAllocStringLen(from->text, length);
        return;
    }
    if (from->type == 14) {
        value->spare[0] = (unsigned short)(from->scale | from->sign << 8);
        *(DWORD *)&value->spare[1] = from->top;
    }
    value->data[0] = from->low;
    value->data[1] = from->high;
}

static inline void answered(HRESULT got, VARIANT *result) {
    DWORD error = GetLastError();
    add(' ');
    if (got == 0) {
        add_number(result->type);
        add(':');
    }
    add_changed(got, result, error);
}

#endif
