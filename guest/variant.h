/* oleaut32 の VARIANT のゲストの、宣言と、中身を書く一行。 */
#ifndef SAKE_GUEST_VARIANT_H
#define SAKE_GUEST_VARIANT_H

#include "safearraydef.h"
#include "unknown.h"

typedef unsigned short WCHAR;

/* 種類と予約の三語と、中身の 8 バイト (二語として見る)。 */
typedef struct {
    VARTYPE type;
    unsigned short spare[3];
    DWORD data[2];
} VARIANT;

IMPORT void WINAPI VariantInit(VARIANT *value);
IMPORT HRESULT WINAPI VariantClear(VARIANT *value);
IMPORT HRESULT WINAPI VariantCopy(VARIANT *to, const VARIANT *from);
IMPORT HRESULT WINAPI VariantCopyInd(VARIANT *to, const VARIANT *from);
IMPORT WCHAR *WINAPI SysAllocStringLen(const WCHAR *text, unsigned length);
IMPORT WCHAR *WINAPI SysAllocStringByteLen(const char *text, unsigned length);
IMPORT void WINAPI SysFreeString(WCHAR *string);

#define VT_BSTR 8
#define VT_DISPATCH 9
#define VT_VARIANT 12
#define VT_UNKNOWN 13
#define VT_RECORD 36
#define VT_CLSID 72
#define VT_ARRAY 0x2000
#define VT_BYREF 0x4000

/* 呼び出しの答え。 */
static inline void add_answer(HRESULT got) {
    DWORD error = GetLastError();
    add('=');
    add_number((DWORD)got);
    add_error(error);
}

static inline void set_variant(VARIANT *value, DWORD type, DWORD low, DWORD high) {
    value->type = (VARTYPE)type;
    value->spare[0] = 0x1111;
    value->spare[1] = 0x2222;
    value->spare[2] = 0x3333;
    value->data[0] = low;
    value->data[1] = high;
}

/* 種類、予約の語、中身。0 でない中身が `other` と同じなら `same`、違う番地なら `new`。 */
static inline void add_variant(const VARIANT *value, DWORD other) {
    DWORD kind = value->type & 0xFFFu;
    int address = (value->type & (VT_ARRAY | VT_BYREF)) != 0 || kind == VT_BSTR || kind == VT_DISPATCH || kind == VT_UNKNOWN;
    int i;
    add_text(" <");
    add_number(value->type);
    for (i = 0; i < 3; i++) {
        add(' ');
        add_number(value->spare[i]);
    }
    add(' ');
    if (value->data[0] != 0 && value->data[0] == other) {
        add_text("same");
    } else if (address && value->data[0] != 0) {
        add_text("new");
    } else {
        add_number(value->data[0]);
    }
    add(' ');
    add_number(value->data[1]);
    if (value->type == VT_BSTR && value->data[0] != 0) {
        const WCHAR *text = (const WCHAR *)value->data[0];
        DWORD bytes = ((const DWORD *)text)[-1];
        add_text(" b");
        add_number(bytes);
        for (i = 0; i < (int)(bytes + 1) / 2 && i < 8; i++) {
            add('.');
            add_number(text[i]);
        }
    }
    add('>');
}

#endif
