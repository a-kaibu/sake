/*
 * oleaut32 の VarCmp と VarBstrCmp の、桁と丸めの端の値、種類の印、比べ方の旗ごとの文字列。
 *
 * - n.左 : NUMBERS の値の全ての組。
 * - k.種類 : 種類 2・8・9・24・2011 の値との、左に置いた答えと右に置いた答え。
 * - e : VT_ERROR の値の組。
 * - o.左 : 地域 0 (符号の順) の VarBstrCmp と VarCmp。
 * - v.地域 : ORDINAL の文字列と VT_EMPTY、VT_I4 の 0 の、左右を入れ替えた VarCmp。
 * - t.旗 : ORDERED の隣どうしと、a と b の間に ASCII の一文字を挟んだ列を ab と比べた答え (0x01 から 0x7F)。
 * - c.旗 : 数字の並びを数として比べる旗 (SORT_DIGITSASNUMBERS) の、COUNTED の列の全ての組。
 * 答えは 番号 最後のエラー (前に 1234)。
 */
#include "varvalue.h"

IMPORT HRESULT WINAPI VarCmp(VARIANT *left, VARIANT *right, DWORD locale, DWORD flags);
IMPORT HRESULT WINAPI VarBstrCmp(WCHAR *left, WCHAR *right, DWORD locale, DWORD flags);

static void got_answer(HRESULT got) {
    DWORD error = GetLastError();
    add(' ');
    add_number((DWORD)got);
    add_error(error);
}

static void numbers(void) {
    static const Sample NUMBERS[] = {
        /* UI1 と BOOL: 0、1、255 と 1、0x100、0x1FF、0x7F00、-1 */
        {17, 0, 0, 0, 0, 0, NULL}, {17, 0, 0, 0, 0, 1, NULL}, {17, 0, 0, 0, 0, 255, NULL}, {11, 0, 0, 0, 0, 1, NULL}, {11, 0, 0, 0, 0, 0x100, NULL}, {11, 0, 0, 0, 0, 0x1FF, NULL}, {11, 0, 0, 0, 0, 0x7F00, NULL}, {11, 0, 0, 0, 0, 0xFFFF, NULL},
        /* 2^24+1 の I4 と I8 と R8、2^24 の R4 */
        {3, 0, 0, 0, 0, 0x1000001, NULL}, {20, 0, 0, 0, 0, 0x1000001, NULL}, {5, 0, 0, 0, 0x41700000, 0x10000000, NULL}, {4, 0, 0, 0, 0, 0x4B800000, NULL},
        /* R4 の最大と無限と -無限、単精度では無限になる一番小さい R8 とその手前、1e300 */
        {4, 0, 0, 0, 0, 0x7F7FFFFF, NULL}, {4, 0, 0, 0, 0, 0x7F800000, NULL}, {4, 0, 0, 0, 0, 0xFF800000, NULL}, {5, 0, 0, 0, 0x47EFFFFF, 0xF0000000, NULL}, {5, 0, 0, 0, 0x47EFFFFF, 0xEFFFFFFF, NULL}, {5, 0, 0, 0, 0x7E37E43C, 0x8800759C, NULL},
        /* R4 の最小の非正規化数、R8 の 1e-50 と 1e-29 と 1e-28 と 0.6e-28 */
        {4, 0, 0, 0, 0, 1, NULL}, {5, 0, 0, 0, 0x358DEE7A, 0x4AD4B81F, NULL}, {5, 0, 0, 0, 0x39E9B9B9, 0x0, NULL}, {5, 0, 0, 0, 0x3A1FB0F6, 0xBE506019, NULL}, {5, 0, 0, 0, 0x3A130390, 0, NULL},
        /* 符号の付いた NaN の R8 と R4 と DATE、信号を出す NaN */
        {5, 0, 0, 0, 0xFFF80000, 0, NULL}, {4, 0, 0, 0, 0, 0xFFC00000, NULL}, {7, 0, 0, 0, 0xFFF80000, 0, NULL}, {5, 0, 0, 0, 0x7FF00000, 1, NULL},
        /* 通貨の端の R8: -922337203685477.625、-922337203685477.5、922337203685477.5、1e15、-1e15 と、R4 の 1234.5678 と 2^50 */
        {5, 0, 0, 0, 0xC30A36E2, 0xEB1C432D, NULL}, {5, 0, 0, 0, 0xC30A36E2, 0xEB1C432C, NULL}, {5, 0, 0, 0, 0x430A36E2, 0xEB1C432C, NULL}, {5, 0, 0, 0, 0x430C6BF5, 0x26340000, NULL}, {5, 0, 0, 0, 0xC30C6BF5, 0x26340000, NULL}, {4, 0, 0, 0, 0, 0x449A522B, NULL}, {4, 0, 0, 0, 0, 0x58800000, NULL},
        /* 通貨の丸めの真ん中の R8: 0.00005、0.00015、0.00025、1.00005 */
        {5, 0, 0, 0, 0x3F0A36E2, 0xEB1C432D, NULL}, {5, 0, 0, 0, 0x3F23A92A, 0x30553261, NULL}, {5, 0, 0, 0, 0x3F30624D, 0xD2F1A9FC, NULL}, {5, 0, 0, 0, 0x3FF00034, 0x6DC5D639, NULL},
        /* CY: 最小、最大、0、0.0001、0.0002、1234.5678、1、1.0001、-0.0001 */
        {6, 0, 0, 0, 0x80000000, 0, NULL}, {6, 0, 0, 0, 0x7FFFFFFF, 0xFFFFFFFF, NULL}, {6, 0, 0, 0, 0, 0, NULL}, {6, 0, 0, 0, 0, 1, NULL}, {6, 0, 0, 0, 0, 2, NULL}, {6, 0, 0, 0, 0, 12345678, NULL}, {6, 0, 0, 0, 0, 10000, NULL}, {6, 0, 0, 0, 0, 10001, NULL}, {6, 0, 0, 0, 0xFFFFFFFF, 0xFFFFFFFF, NULL},
        /* I8 の 922337203685477 と 922337203685476 と負の組 */
        {20, 0, 0, 0, 0x000346DC, 0x5D638865, NULL}, {20, 0, 0, 0, 0x000346DC, 0x5D638864, NULL}, {20, 0, 0, 0, 0xFFFCB923, 0xA29C779B, NULL}, {20, 0, 0, 0, 0xFFFCB923, 0xA29C779C, NULL},
        /* 2^96 の R8 とその手前、-2^96 */
        {5, 0, 0, 0, 0x45F00000, 0, NULL}, {5, 0, 0, 0, 0x45EFFFFF, 0xFFFFFFFF, NULL}, {5, 0, 0, 0, 0xC5F00000, 0, NULL},
        /* DECIMAL: 最大、-最大、最大の桁 28 と桁 27 で一桁落とした値、符号 1・0x80・0x81・0xFF の 1、0、1e-28 */
        {14, 0, 0, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF, NULL}, {14, 0, 0x80, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF, NULL}, {14, 28, 0, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF, NULL}, {14, 27, 0, 0x19999999, 0x99999999, 0x99999999, NULL},
        {14, 0, 1, 0, 0, 1, NULL}, {14, 0, 0x80, 0, 0, 1, NULL}, {14, 0, 0x81, 0, 0, 1, NULL}, {14, 0, 0xFF, 0, 0, 1, NULL}, {14, 0, 0, 0, 0, 0, NULL}, {14, 28, 0, 0, 0, 1, NULL}, {14, 28, 0x80, 0, 0, 0, NULL},
    };
    DWORD left;
    DWORD right;
    for (left = 0; left < sizeof NUMBERS / sizeof NUMBERS[0]; left++) {
        for (right = 0; right < sizeof NUMBERS / sizeof NUMBERS[0]; right++) {
            VARIANT first, second;
            if (right % 36 == 0) {
                if (right != 0) {
                    finish();
                }
                add_text("n.");
                add_number(left);
                add('.');
                add_number(right);
            }
            sample(&first, &NUMBERS[left]);
            sample(&second, &NUMBERS[right]);
            SetLastError(MARK);
            got_answer(VarCmp(&first, &second, ENGLISH, 0));
        }
        finish();
    }
}

static void kinds(void) {
    static const DWORD KINDS[] = {0, 1, 2, 8, 9, 10, 12, 13, 15, 16, 18, 19, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 36, 37, 38, 39, 64, 65, 0x2000, 0x2001, 0x2002, 0x2008, 0x200C, 0x2012, 0x2018, 0x2024, 0x2040, 0x4002, 0x4012, 0x6003, 0x6011, 0x8000, 0x8001, 0x8002, 0x8008, 0x8009, 0x800A, 0x8012, 0x8016, 0xA011, 0xC003, 0x1002, 0x3011, 0x0102, 0x0FFF, 0xFFFF};
    static const DWORD OTHERS[] = {2, 8, 9, 10, 24, 0x2011};
    DWORD i;
    DWORD j;
    for (i = 0; i < sizeof KINDS / sizeof KINDS[0]; i++) {
        add_text("k.");
        add_number(KINDS[i]);
        for (j = 0; j < sizeof OTHERS / sizeof OTHERS[0]; j++) {
            VARIANT first, second;
            VariantInit(&first);
            VariantInit(&second);
            first.type = (VARTYPE)KINDS[i];
            second.type = (VARTYPE)OTHERS[j];
            add_text(" |");
            SetLastError(MARK);
            got_answer(VarCmp(&first, &second, ENGLISH, 0));
            SetLastError(MARK);
            got_answer(VarCmp(&second, &first, ENGLISH, 0));
        }
        finish();
    }
}

static void errors(void) {
    static const DWORD VALUES[] = {0, 1, 7, 0x80004005, 0xFFFFFFFF};
    DWORD left;
    DWORD right;
    add_text("e");
    for (left = 0; left < sizeof VALUES / sizeof VALUES[0]; left++) {
        for (right = 0; right < sizeof VALUES / sizeof VALUES[0]; right++) {
            VARIANT first, second;
            VariantInit(&first);
            VariantInit(&second);
            first.type = second.type = 10;
            first.data[0] = VALUES[left];
            second.data[0] = VALUES[right];
            SetLastError(MARK);
            got_answer(VarCmp(&first, &second, ENGLISH, 0));
        }
    }
    finish();
}

static HRESULT ordered(WCHAR *left, WCHAR *right, DWORD locale, DWORD flags) {
    HRESULT got;
    SetLastError(MARK);
    got = VarBstrCmp(left, right, locale, flags);
    got_answer(got);
    return got;
}

/* 長さが 0・1・奇数・偶数の BSTR。 */
static const struct {
    DWORD bytes;
    WCHAR units[4];
} ORDINAL[] = {{0, {0}}, {1, {'a'}}, {2, {'a'}}, {2, {'A'}}, {3, {'a', 'b'}}, {4, {'a', 0}}, {4, {'a', 'b'}}, {6, {'a', 0, 'b'}}, {6, {'a', 'b', 0}}, {2, {0}}, {4, {0, 0}}, {2, {0xFF}}, {2, {0x100}}, {2, {0x8000}}, {2, {0x7FFF}}, {2, {0xFFFF}}};

static void ordinal(void) {
    DWORD left;
    DWORD right;
    for (left = 0; left < sizeof ORDINAL / sizeof ORDINAL[0]; left++) {
        add_text("o.");
        add_number(left);
        for (right = 0; right < sizeof ORDINAL / sizeof ORDINAL[0]; right++) {
            VARIANT first, second;
            VariantInit(&first);
            VariantInit(&second);
            first.type = second.type = VT_BSTR;
            first.data[0] = (DWORD)SysAllocStringByteLen((const char *)ORDINAL[left].units, ORDINAL[left].bytes);
            second.data[0] = (DWORD)SysAllocStringByteLen((const char *)ORDINAL[right].units, ORDINAL[right].bytes);
            add_text(" |");
            ordered((WCHAR *)first.data[0], (WCHAR *)second.data[0], 0, 0);
            ordered((WCHAR *)first.data[0], (WCHAR *)second.data[0], 0, 1);
            ordered((WCHAR *)first.data[0], (WCHAR *)second.data[0], 0, 0x30001);
            ordered((WCHAR *)first.data[0], (WCHAR *)second.data[0], 0, 0x40);
            SetLastError(MARK);
            got_answer(VarCmp(&first, &second, 0, 0));
            VariantClear(&first);
            VariantClear(&second);
        }
        finish();
    }
}

/* 文字列と、VT_EMPTY と数。 */
static void valueless(DWORD locale) {
    static const VARTYPE OTHERS[] = {0, 3};
    DWORD at;
    DWORD i;
    add_text("v.");
    add_number(locale);
    for (at = 0; at < sizeof ORDINAL / sizeof ORDINAL[0]; at++) {
        VARIANT first;
        VariantInit(&first);
        first.type = VT_BSTR;
        first.data[0] = (DWORD)SysAllocStringByteLen((const char *)ORDINAL[at].units, ORDINAL[at].bytes);
        add_text(" |");
        for (i = 0; i < sizeof OTHERS / sizeof OTHERS[0]; i++) {
            VARIANT second;
            VariantInit(&second);
            second.type = OTHERS[i];
            SetLastError(MARK);
            got_answer(VarCmp(&first, &second, locale, 0));
            SetLastError(MARK);
            got_answer(VarCmp(&second, &first, locale, 0));
        }
        VariantClear(&first);
    }
    finish();
}

static WCHAR *text(const char *from) {
    WCHAR units[24];
    DWORD length = 0;
    while (from[length] != 0) {
        units[length] = (WCHAR)(unsigned char)from[length];
        length++;
    }
    return SysAllocStringLen(units, length);
}

static void flagged(DWORD locale, DWORD flags) {
    static const char *const PAIRS[][2] = {{"a", "A"}, {"a", "B"}, {"a-b", "ab"}, {"a-b", "aB"}, {"a-b", "a-b"}, {"a-", "a"}, {"-", "a"}, {"-", "-"}, {"-", "'"}, {"a'b", "a-b"}, {"co-op", "coop"}, {"co-op", "COOP"}, {"a b", "ab"}, {"a_b", "a.b"}, {"10", "9"}, {"a10", "a9"}, {"a010", "a10"}, {"a10", "a010"}, {"010", "9"}, {"00", "0"}, {"1.10", "1.9"}, {"1a", "10"}, {"10a", "9b"}, {"a1b2", "a1b10"}, {"99999999999", "100000000000"}, {"a\\b", "a/b"}, {"$1", "1"}, {"+1", "1"}};
    DWORD i;
    WCHAR *plain = text("ab");
    add_text("t.");
    add_number(locale);
    add('.');
    add_number(flags);
    for (i = 0; i < sizeof PAIRS / sizeof PAIRS[0]; i++) {
        WCHAR *left = text(PAIRS[i][0]);
        WCHAR *right = text(PAIRS[i][1]);
        ordered(left, right, locale, flags);
        SysFreeString(left);
        SysFreeString(right);
    }
    finish();
    for (i = 1; i < 0x80; i++) {
        WCHAR units[3];
        WCHAR *left;
        if (i % 32 == 0 || i == 1) {
            if (i != 1) {
                finish();
            }
            add_text("u.");
            add_number(locale);
            add('.');
            add_number(flags);
            add('.');
            add_number(i);
        }
        units[0] = 'a';
        units[1] = (WCHAR)i;
        units[2] = 'b';
        left = SysAllocStringLen(units, 3);
        ordered(left, plain, locale, flags);
        SysFreeString(left);
    }
    finish();
    SysFreeString(plain);
}

/* 数字の並びを含む列の全ての組。 */
static void counted(DWORD flags) {
    static const char *const COUNTED[] = {"0", "00", "000", "1", "01", "001", "2", "9", "10", "010", "99", "0a", "00a", "1a", "01a", "1A", "01A", "10a", "010a", "010b", "1-", "01-", "-1", "-01", "a1", "a01", "a1b1", "a01b1", "a1b01", "a01b01", "a", "b", "-", "_", " ", ":", "1 ", "01 ", "1.5", "1.05", "01.5", "99999999999999999999", "100000000000000000000", "0099999999999999999999", "a1b", "A01b", "a1B", "a01b"};
    DWORD left;
    DWORD right;
    for (left = 0; left < sizeof COUNTED / sizeof COUNTED[0]; left++) {
        WCHAR *first = text(COUNTED[left]);
        add_text("c.");
        add_number(flags);
        add('.');
        add_number(left);
        for (right = 0; right < sizeof COUNTED / sizeof COUNTED[0]; right++) {
            WCHAR *second = text(COUNTED[right]);
            ordered(first, second, ENGLISH, flags);
            SysFreeString(second);
        }
        finish();
        SysFreeString(first);
    }
}

void entry(void) {
    static const DWORD FLAGS[] = {0, 1, 2, 4, 5, 8, 9, 0x10, 0x20, 0x30, 0x11, 0x1000, 0x1001, 0x1004, 0x10000, 0x20000, 0x30001, 0x08000000, 0x10000000, 0x40000000, 0x5803103F, 0x12, 0x22, 0x21, 0x3000E, 0x30028};
    static const DWORD COUNTED[] = {8, 9, 0x18, 0x1008, 0x1009, 0xC, 0xD};
    static const DWORD JAPANESE[] = {0, 1, 4, 8, 9, 0x1000, 0x30001};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("varcmpedge: start\r\n");
    numbers();
    kinds();
    errors();
    ordinal();
    valueless(0);
    valueless(ENGLISH);
    valueless(0x9999);
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        flagged(ENGLISH, FLAGS[i]);
    }
    for (i = 0; i < sizeof JAPANESE / sizeof JAPANESE[0]; i++) {
        flagged(0x411, JAPANESE[i]);
    }
    for (i = 0; i < sizeof COUNTED / sizeof COUNTED[0]; i++) {
        counted(COUNTED[i]);
    }
    put("varcmpedge: end\r\n");
    ExitProcess(42);
}
