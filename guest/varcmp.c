/* oleaut32 の VarCmp の、値の全ての組のゲスト。書き方は guest/varpair.h。答え (0 から 3) は VT_I4 の値として書く。 */
#define NAME "varcmp"
#define COMPUTE compared
#include "varvalue.h"

IMPORT HRESULT WINAPI VarCmp(VARIANT *left, VARIANT *right, DWORD locale, DWORD flags);

static HRESULT compared(VARIANT *left, VARIANT *right, VARIANT *result) {
    HRESULT got = VarCmp(left, right, ENGLISH, 0);
    if ((DWORD)got > 3) {
        return got;
    }
    result->type = 3;
    result->data[0] = (DWORD)got;
    return 0;
}

#include "varpair.h"
