/*
 * oleaut32 の VarCmp の、参照・配列・オブジェクト・他の種類と、端の値、旗とロケール、VarBstrCmp。
 *
 * - k.左.右 : 種類 0 から 24 と印の付いた種類の組 (値は PLACED)。
 * - e.左.右 : EDGES の値の全ての組。
 * - s.左.右 : 文字列の全ての組の、旗 0・1・0x30001 (大文字と小文字、かなの種類、幅を区別しない) の VarBstrCmp と、旗 0 の VarCmp。
 * - f.旗、l.ロケール、b.ロケール : 旗とロケールごと (b は断られる旗 0x40 も付ける) の、五組の文字列と数。
 * 答えは 番号 最後のエラー (前に 1234)。
 */
#include "varvalue.h"

IMPORT HRESULT WINAPI VarCmp(VARIANT *left, VARIANT *right, DWORD locale, DWORD flags);
IMPORT HRESULT WINAPI VarBstrCmp(WCHAR *left, WCHAR *right, DWORD locale, DWORD flags);

#define BYREF 0x4000
#define ARRAY 0x2000

static VARIANT target;
static VARIANT nested;
static DWORD words[4] = {7, 0, 0, 0};

static void place(VARIANT *value, DWORD type) {
    static const DWORD PLACED = 7;
    VariantInit(value);
    value->type = (VARTYPE)type;
    switch (type) {
    case BYREF | 2:
    case BYREF | 3:
    case BYREF | 11:
    case BYREF | 17:
    case BYREF | 20:
    case BYREF | 6:
        value->data[0] = (DWORD)words;
        break;
    case BYREF | 12:
        VariantInit(&target);
        target.type = 3;
        target.data[0] = 5;
        value->data[0] = (DWORD)&target;
        break;
    case BYREF | 14:
        VariantInit(&nested);
        nested.data[0] = 9;
        value->data[0] = (DWORD)&nested;
        break;
    case 2:
    case 3:
    case 10:
    case 16:
    case 17:
    case 18:
    case 19:
    case 20:
    case 21:
    case 22:
    case 23:
        value->data[0] = PLACED;
        break;
    default:
        break;
    }
}

static void got_answer(HRESULT got) {
    DWORD error = GetLastError();
    add(' ');
    add_number((DWORD)got);
    add_error(error);
}

static void kinds(void) {
    static const DWORD MARKED[] = {BYREF, BYREF | 1, BYREF | 2, BYREF | 3, BYREF | 6, BYREF | 11, BYREF | 12, BYREF | 14, BYREF | 17, BYREF | 20, ARRAY | 17, ARRAY, 36, 64, 72, 0x1002, 0x8003};
    DWORD left;
    DWORD right;
    for (left = 0; left < 25 + sizeof MARKED / sizeof MARKED[0]; left++) {
        DWORD kind = left < 25 ? left : MARKED[left - 25];
        add_text("k.");
        add_number(kind);
        for (right = 0; right < 25 + sizeof MARKED / sizeof MARKED[0]; right++) {
            VARIANT first, second;
            if (right == 25) {
                finish();
                add_text("k.");
                add_number(kind);
                add_text(".marked");
            }
            place(&first, kind);
            place(&second, right < 25 ? right : MARKED[right - 25]);
            SetLastError(MARK);
            got_answer(VarCmp(&first, &second, ENGLISH, 0));
        }
        finish();
    }
}

static void edges(void) {
    static const Sample EDGES[] = {
        /* I8 と UI8: 2^53、2^53+1、最大、最小、-1、0 */
        {20, 0, 0, 0, 0x200000, 0, NULL}, {20, 0, 0, 0, 0x200000, 1, NULL}, {20, 0, 0, 0, 0x7FFFFFFF, 0xFFFFFFFF, NULL}, {20, 0, 0, 0, 0x80000000, 0, NULL}, {20, 0, 0, 0, 0xFFFFFFFF, 0xFFFFFFFF, NULL},
        {21, 0, 0, 0, 0x80000000, 0, NULL}, {21, 0, 0, 0, 0xFFFFFFFF, 0xFFFFFFFF, NULL}, {21, 0, 0, 0, 0x7FFFFFFF, 0xFFFFFFFF, NULL}, {19, 0, 0, 0, 0, 0xFFFFFFFF, NULL}, {18, 0, 0, 0, 0, 0xFFFF, NULL}, {16, 0, 0, 0, 0, 0xFF, NULL}, {3, 0, 0, 0, 0, 0xFFFFFFFF, NULL}, {2, 0, 0, 0, 0, 0xFFFF, NULL}, {11, 0, 0, 0, 0, 1, NULL}, {11, 0, 0, 0, 0, 0xFFFF, NULL},
        /* R8: 2^53、2^63、-0、0、無限、-無限、NaN、0.1、0.1 の隣、922337203685477.5807 */
        {5, 0, 0, 0, 0x43400000, 0, NULL}, {5, 0, 0, 0, 0x43E00000, 0, NULL}, {5, 0, 0, 0, 0x80000000, 0, NULL}, {5, 0, 0, 0, 0, 0, NULL}, {5, 0, 0, 0, 0x7FF00000, 0, NULL}, {5, 0, 0, 0, 0xFFF00000, 0, NULL}, {5, 0, 0, 0, 0x7FF80000, 0, NULL}, {5, 0, 0, 0, 0x3FB99999, 0x9999999A, NULL}, {5, 0, 0, 0, 0x3FB99999, 0x9999999B, NULL}, {5, 0, 0, 0, 0x430A36E2, 0xEB1C432D, NULL},
        /* R4: 0.1、無限、NaN、-0 */
        {4, 0, 0, 0, 0, 0x3DCCCCCD, NULL}, {4, 0, 0, 0, 0, 0x7F800000, NULL}, {4, 0, 0, 0, 0, 0x7FC00000, NULL}, {4, 0, 0, 0, 0, 0x80000000, NULL},
        /* DATE: 0.1、NaN */
        {7, 0, 0, 0, 0x3FB99999, 0x9999999A, NULL}, {7, 0, 0, 0, 0x7FF80000, 0, NULL},
        /* CY: 0.1、最大、0 */
        {6, 0, 0, 0, 0, 1000, NULL}, {6, 0, 0, 0, 0x7FFFFFFF, 0xFFFFFFFF, NULL}, {6, 0, 0, 0, 0, 0, NULL},
        /* DECIMAL: 0.1、0.10、0.1000000000000000055、-0、0.00、2^63、最大、-最大、1e-28、922337203685477.5807、符号が 1 */
        {14, 1, 0, 0, 0, 1, NULL}, {14, 2, 0, 0, 0, 10, NULL}, {14, 19, 0, 0, 0x0DE0B6B3, 0xA7640037, NULL}, {14, 0, 0x80, 0, 0, 0, NULL}, {14, 2, 0, 0, 0, 0, NULL}, {14, 0, 0, 0, 0x80000000, 0, NULL}, {14, 0, 0, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF, NULL}, {14, 0, 0x80, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF, NULL}, {14, 28, 0, 0, 0, 1, NULL}, {14, 4, 0, 0, 0x7FFFFFFF, 0xFFFFFFFF, NULL}, {14, 0, 1, 0, 0, 1, NULL},
        {0, 0, 0, 0, 0, 0, NULL},
    };
    DWORD left;
    DWORD right;
    for (left = 0; left < sizeof EDGES / sizeof EDGES[0]; left++) {
        add_text("e.");
        add_number(left);
        for (right = 0; right < sizeof EDGES / sizeof EDGES[0]; right++) {
            VARIANT first, second;
            if (right == 24) {
                finish();
                add_text("e.");
                add_number(left);
                add_text(".more");
            }
            sample(&first, &EDGES[left]);
            sample(&second, &EDGES[right]);
            SetLastError(MARK);
            got_answer(VarCmp(&first, &second, ENGLISH, 0));
        }
        finish();
    }
}

/* 文字列。0 は NULL。 */
static const struct {
    const char *text;
    DWORD bytes;
} STRINGS[] = {
    {"", 0}, {"a", 2}, {"A", 2}, {"b", 2}, {"B", 2}, {"ab", 4}, {"aB", 4}, {"a-b", 6}, {"a'b", 6}, {"a b", 6}, {"10", 4}, {"9", 2}, {"a\0b", 6}, {"a\0", 4}, {"\0", 2}, {"a", 1}, {"ab", 3}, {"_", 2}, {"-", 2}, {"co-op", 10}, {"coop", 8}, {"a\x01", 4},
};
#define STRING_COUNT (sizeof STRINGS / sizeof STRINGS[0] + 1)

static WCHAR *string(DWORD at) {
    WCHAR units[8];
    DWORD i;
    if (at == 0) {
        return NULL;
    }
    for (i = 0; i < (STRINGS[at - 1].bytes + 1) / 2; i++) {
        units[i] = (WCHAR)(unsigned char)STRINGS[at - 1].text[i];
    }
    return SysAllocStringByteLen((const char *)units, STRINGS[at - 1].bytes);
}

static void texts(void) {
    DWORD left;
    DWORD right;
    for (left = 0; left < STRING_COUNT; left++) {
        for (right = 0; right < STRING_COUNT; right++) {
            static const DWORD FLAGS[] = {0, 1, 0x30001};
            VARIANT first, second;
            DWORD i;
            if (right % 6 == 0) {
                if (right != 0) {
                    finish();
                }
                add_text("s.");
                add_number(left);
                add('.');
                add_number(right);
            }
            VariantInit(&first);
            VariantInit(&second);
            first.type = VT_BSTR;
            second.type = VT_BSTR;
            first.data[0] = (DWORD)string(left);
            second.data[0] = (DWORD)string(right);
            add_text(" |");
            for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
                SetLastError(MARK);
                got_answer(VarBstrCmp((WCHAR *)first.data[0], (WCHAR *)second.data[0], ENGLISH, FLAGS[i]));
            }
            SetLastError(MARK);
            got_answer(VarCmp(&first, &second, ENGLISH, 0));
            VariantClear(&first);
            VariantClear(&second);
        }
        finish();
    }
}

static void settings(DWORD locale, DWORD flags) {
    static const unsigned char PAIRS[][2] = {{2, 3}, {3, 4}, {2, 2}, {7, 8}, {1, 0}};
    VARIANT first, second;
    DWORD i;
    for (i = 0; i < sizeof PAIRS / sizeof PAIRS[0]; i++) {
        VariantInit(&first);
        VariantInit(&second);
        first.type = VT_BSTR;
        second.type = VT_BSTR;
        first.data[0] = (DWORD)string(PAIRS[i][0]);
        second.data[0] = (DWORD)string(PAIRS[i][1]);
        SetLastError(MARK);
        got_answer(VarBstrCmp((WCHAR *)first.data[0], (WCHAR *)second.data[0], locale, flags));
        SetLastError(MARK);
        got_answer(VarCmp(&first, &second, locale, flags));
        VariantClear(&first);
        VariantClear(&second);
    }
    place(&first, 2);
    place(&second, 3);
    SetLastError(MARK);
    got_answer(VarCmp(&first, &second, locale, flags));
    finish();
}

void entry(void) {
    static const DWORD LOCALES[] = {0, 0x400, 0x800, 0x409, 0x411, 0x7F, 0x9999, 0x10411};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("varcmpkind: start\r\n");
    kinds();
    edges();
    texts();
    for (i = 0; i < 32; i++) {
        add_text("f.");
        add_hex(1u << i, 8);
        settings(ENGLISH, 1u << i);
    }
    for (i = 0; i < sizeof LOCALES / sizeof LOCALES[0]; i++) {
        add_text("l.");
        add_number(LOCALES[i]);
        settings(LOCALES[i], 0);
    }
    for (i = 0; i < sizeof LOCALES / sizeof LOCALES[0]; i++) {
        add_text("b.");
        add_number(LOCALES[i]);
        settings(LOCALES[i], 0x40);
    }
    put("varcmpkind: end\r\n");
    ExitProcess(42);
}
