/*
 * oleaut32 の VARIANT の計算の、参照・配列・オブジェクト・他の種類と、答えの置き場所と、符号の反転。書き方は guest/varvalue.h。
 *
 * - k.左.右 : 種類 0 から 24 と印の付いた種類の組 (数の組は guest/varpair.h の各ゲスト) の、和・差・積・商・整数の商・剰余。
 * - t.番号.種類 : 文字列 (TEXTS の並び、最後は NULL) と、その種類の 1 との六つの計算。
 * - neg.種類.値 : VarNeg。n.種類 は全ての種類の VarNeg で、答えの置き場所には前に VT_I4 が入っている。
 * - 他の行は、答えの置き場所の測り。
 */
#include "varvalue.h"

#define BYREF 0x4000
#define ARRAY 0x2000

static const Compute COMPUTES[] = {VarAdd, VarSub, VarMul, VarDiv, VarIdiv, VarMod};

/* 参照の先。 */
static VARIANT target;
static DWORD words[4] = {7, 0, 0, 0};

static void place(VARIANT *value, DWORD type) {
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
        VariantInit(&target);
        target.data[0] = 9;
        value->data[0] = (DWORD)&target;
        break;
    case 2:
    case 3:
    case 10:
    case 16:
    case 18:
    case 19:
    case 21:
    case 22:
    case 23:
        value->data[0] = 7;
        break;
    default:
        break;
    }
}

static void pair(DWORD left, DWORD right) {
    DWORD i;
    add_text("k.");
    add_number(left);
    add('.');
    add_number(right);
    for (i = 0; i < sizeof COMPUTES / sizeof COMPUTES[0]; i++) {
        VARIANT first, second, result;
        HRESULT got;
        place(&first, left);
        place(&second, right);
        VariantInit(&result);
        SetLastError(MARK);
        got = COMPUTES[i](&first, &second, &result);
        answered(got, &result);
    }
    finish();
}

/* 文字列と、種類 `type` の 1。 */
static void spelled(DWORD at, const char *from, DWORD type) {
    static const Sample ONES[] = {
        {2, 0, 0, 0, 0, 1, NULL}, {4, 0, 0, 0, 0, 0x3F800000, NULL}, {5, 0, 0, 0, 0x3FF00000, 0, NULL}, {6, 0, 0, 0, 0, 10000, NULL}, {7, 0, 0, 0, 0x3FF00000, 0, NULL}, {14, 0, 0, 0, 0, 1, NULL}, {20, 0, 0, 0, 0, 1, NULL}, {0, 0, 0, 0, 0, 0, NULL}, {1, 0, 0, 0, 0, 0, NULL},
    };
    DWORD i;
    add_text("t.");
    add_number(at);
    add('.');
    add_number(ONES[type].type);
    for (i = 0; i < sizeof COMPUTES / sizeof COMPUTES[0]; i++) {
        WCHAR units[64];
        VARIANT left, right, result;
        HRESULT got;
        DWORD length = 0;
        VariantInit(&left);
        left.type = VT_BSTR;
        if (from != NULL) {
            for (; from[length] != 0; length++) {
                units[length] = (unsigned char)from[length];
            }
            left.data[0] = (DWORD)SysAllocStringLen(units, length);
        }
        sample(&right, &ONES[type]);
        VariantInit(&result);
        SetLastError(MARK);
        got = COMPUTES[i](&left, &right, &result);
        answered(got, &result);
        VariantClear(&left);
    }
    finish();
}

static void text(VARIANT *value, char unit) {
    WCHAR units[1];
    units[0] = (WCHAR)unit;
    VariantInit(value);
    value->type = VT_BSTR;
    value->data[0] = (DWORD)SysAllocStringLen(units, 1);
}

/* 計算の後の、答えの置き場所。前に入れた種類の値が残るか。 */
static void held(void) {
    DWORD i;
    for (i = 0; i < sizeof COMPUTES / sizeof COMPUTES[0]; i++) {
        VARIANT left, right, result;
        HRESULT got;
        add_text("over.");
        add_number(i);
        place(&left, 3);
        place(&right, 2);
        text(&result, 'x');
        result.spare[0] = 0x1111;
        result.spare[1] = 0x2222;
        result.spare[2] = 0x3333;
        SetLastError(MARK);
        got = COMPUTES[i](&left, &right, &result);
        add(' ');
        add_number(result.spare[0]);
        add('.');
        add_number(result.spare[1]);
        add('.');
        add_number(result.spare[2]);
        answered(got, &result);
        /* 失敗したとき。 */
        place(&left, 3);
        place(&right, 10);
        text(&result, 'x');
        SetLastError(MARK);
        got = COMPUTES[i](&left, &right, &result);
        add(' ');
        add_number((DWORD)got);
        add('=');
        add_number(result.type);
        add_error(GetLastError());
        /* 右と同じ置き場所。 */
        place(&left, 3);
        place(&right, 2);
        SetLastError(MARK);
        got = COMPUTES[i](&left, &right, &right);
        answered(got, &right);
        /* 左と同じ置き場所。 */
        place(&left, 3);
        place(&right, 2);
        SetLastError(MARK);
        got = COMPUTES[i](&left, &right, &left);
        answered(got, &left);
        /* 上のバイトだけの違う種類。 */
        finish();
    }
}

static void negated(const Sample *from) {
    VARIANT value, result;
    HRESULT got;
    add_text("neg.");
    add_number(from->type);
    sample(&value, from);
    VariantInit(&result);
    SetLastError(MARK);
    got = VarNeg(&value, &result);
    answered(got, &result);
    /* 同じ置き場所。 */
    SetLastError(MARK);
    got = VarNeg(&value, &value);
    answered(got, &value);
    finish();
}

void entry(void) {
    static const unsigned short TYPES[] = {
        0, 1, 2, 3, 9, 10, 12, 13, 14, 15, 16, 18, 19, 21, 22, 23, 24, 25, 26, 36, 37, 64, 72, 0x1003, 0x2003, 0x8003, 0x0FFF,
        BYREF, BYREF | 1, BYREF | 2, BYREF | 3, BYREF | 6, BYREF | 11, BYREF | 12, BYREF | 14, BYREF | 17, BYREF | 20, BYREF | ARRAY | 3,
    };
    static const WCHAR SPACES[] = {' ', '7', ' ', 0};
    static const Sample NEGATED[] = {
        {0, 0, 0, 0, 0, 0, NULL}, {1, 0, 0, 0, 0, 0, NULL}, {2, 0, 0, 0, 0, 0x8000, NULL}, {2, 0, 0, 0, 0, 7, NULL}, {2, 0, 0, 0, 0, 0, NULL},
        {3, 0, 0, 0, 0, 0x80000000, NULL}, {3, 0, 0, 0, 0, 0x8000, NULL}, {3, 0, 0, 0, 0, 0xFFFFFFFF, NULL}, {4, 0, 0, 0, 0, 0x80000000, NULL}, {4, 0, 0, 0, 0, 0x7F7FFFFF, NULL}, {4, 0, 0, 0, 0, 0x7F800000, NULL}, {4, 0, 0, 0, 0, 0x7F800001, NULL}, {4, 0, 0, 0, 0, 0x7FC00000, NULL},
        {5, 0, 0, 0, 0x3FF00000, 0, NULL}, {5, 0, 0, 0, 0x7FF00000, 0, NULL}, {5, 0, 0, 0, 0x7FF00000, 1, NULL}, {5, 0, 0, 0, 0x7FF80000, 0, NULL},
        {6, 0, 0, 0, 0x80000000, 0, NULL}, {6, 0, 0, 0, 0x7FFFFFFF, 0xFFFFFFFF, NULL}, {6, 0, 0, 0, 0, 0, NULL},
        {7, 0, 0, 0, 0x40E57C00, 0, NULL}, {7, 0, 0, 0, 0x41469240, 0xE0000000, NULL}, {7, 0, 0, 0, 0xC1241034, 0, NULL}, {7, 0, 0, 0, 0, 0, NULL},
        {8, 0, 0, 0, 0, 0, SPACES}, {8, 0, 0, 0, 0, 0, SPACES + 3}, {9, 0, 0, 0, 0, 0, NULL}, {10, 0, 0, 0, 0, 7, NULL}, {11, 0, 0, 0, 0, 0xFFFF, NULL}, {11, 0, 0, 0, 0, 0, NULL}, {11, 0, 0, 0, 0, 7, NULL}, {13, 0, 0, 0, 0, 0, NULL},
        {14, 3, 0, 1, 2, 3, NULL}, {14, 3, 0x80, 1, 2, 3, NULL}, {14, 3, 0, 0, 0, 0, NULL}, {15, 0, 0, 0, 0, 0, NULL}, {16, 0, 0, 0, 0, 7, NULL}, {17, 0, 0, 0, 0, 0, NULL}, {17, 0, 0, 0, 0, 1, NULL}, {17, 0, 0, 0, 0, 255, NULL}, {18, 0, 0, 0, 0, 7, NULL}, {19, 0, 0, 0, 0, 7, NULL},
        {20, 0, 0, 0, 0x80000000, 0, NULL}, {20, 0, 0, 0, 0, 7, NULL}, {20, 0, 0, 0, 0, 0, NULL}, {21, 0, 0, 0, 0, 7, NULL}, {22, 0, 0, 0, 0, 7, NULL}, {23, 0, 0, 0, 0, 7, NULL}, {24, 0, 0, 0, 0, 7, NULL},
    };
    static const char *const TEXTS[] = {
        "0.1234567890123456789012345", "1e400", "1e-400", "922337203685477.58075", "2147483648", "True", "1/2/2024", "$5", "(5)", "&HFFFFFFFF", "&H8000", " 7 ", "9007199254740993", "",
    };
    static const unsigned char PLAIN[] = {0, 1, 2, 3, 14};
    DWORD i, j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("varkinds: start\r\n");
    for (i = 0; i < sizeof TYPES / sizeof TYPES[0]; i++) {
        for (j = 0; j < sizeof PLAIN; j++) {
            pair(TYPES[i], PLAIN[j]);
            pair(PLAIN[j], TYPES[i]);
        }
        pair(TYPES[i], TYPES[i]);
        pair(TYPES[i], 10);
        pair(10, TYPES[i]);
    }
    for (i = 0; i <= sizeof TEXTS / sizeof TEXTS[0]; i++) {
        for (j = 0; j < 9; j++) {
            spelled(i, i < sizeof TEXTS / sizeof TEXTS[0] ? TEXTS[i] : NULL, j);
        }
    }
    held();
    for (i = 0; i < sizeof NEGATED / sizeof NEGATED[0]; i++) {
        negated(&NEGATED[i]);
    }
    for (i = 0; i < sizeof TYPES / sizeof TYPES[0]; i++) {
        VARIANT value, result;
        HRESULT got;
        place(&value, TYPES[i]);
        VariantInit(&result);
        result.type = 3;
        add_text("n.");
        add_number(TYPES[i]);
        SetLastError(MARK);
        got = VarNeg(&value, &result);
        answered(got, &result);
        finish();
    }
    put("varkinds: end\r\n");
    ExitProcess(42);
}
