/*
 * rpcrt4 の UUID と文字列 (Uuid*・RpcStringFree*)。
 *
 * - text<A|W>.<番号>: UuidToString の答え、文字列、プロセスのヒープのブロックの大きさ (HeapSize) と、RpcStringFree の答えと、その後の
 *   変数 (NULL なら 0)。
 * - free<A|W>.null: NULL を持つ変数の RpcStringFree。
 * - from<A|W>.<番号>: UuidFromString の答えと書いた 16 バイト (先に 0xAA で埋める)。TEXTS の順。
 * - unit<A|W>.<字>: 正しい文字列の、ハイフンの所と桁の所と終わりの後ろに、0x01 から 0xFF の字を置く。読めた字だけを書く。
 * - equal.*・nil.*: 答えと、状態の変数 (先に 0x5A5A5A5A)。equal.<n> は n 番目のバイトだけが違う。null は NULL の引数。
 * - create.*: UuidCreate・UuidCreateSequential の、版と種類の桁と、二度の答えが違うこと。値は書かない。UuidCreateSequential の答えは
 *   網の番地の有無で 0 か 1824 なので、そのどちらかであることを書く。
 *
 * 各呼び出しの前に最後のエラーを 1234 にし、変わったら `!<値>` を書く。
 */
#include "row.h"

typedef unsigned short WCHAR;

typedef union {
    unsigned char bytes[16];
    DWORD words[4];
} ID;

IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT SIZE_T WINAPI HeapSize(HANDLE heap, DWORD flags, const void *block);

IMPORT long WINAPI RpcStringFreeA(char **text);
IMPORT long WINAPI RpcStringFreeW(WCHAR **text);
IMPORT long WINAPI UuidCreate(ID *id);
IMPORT long WINAPI UuidCreateNil(ID *id);
IMPORT long WINAPI UuidCreateSequential(ID *id);
IMPORT int WINAPI UuidEqual(ID *left, ID *right, long *status);
IMPORT long WINAPI UuidFromStringA(const char *text, ID *id);
IMPORT long WINAPI UuidFromStringW(const WCHAR *text, ID *id);
IMPORT int WINAPI UuidIsNil(ID *id, long *status);
IMPORT long WINAPI UuidToStringA(const ID *id, char **text);
IMPORT long WINAPI UuidToStringW(const ID *id, WCHAR **text);

static const ID IDS[] = {
    {{0x67, 0x45, 0x23, 0x01, 0xAB, 0x89, 0xEF, 0xCD, 0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF}},
    {{0}},
    {{0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF}},
};

static const char *const TEXTS[] = {
    "01234567-89ab-cdef-0123-456789abcdef", "01234567-89AB-CDEF-0123-456789ABCDEF", "{01234567-89ab-cdef-0123-456789abcdef}",
    "", "0", "01234567", "01234567-", "01234567-89ab-cdef-0123-456789abcde", "01234567-89ab-cdef-0123-456789abcdef0",
    "01234567-89ab-cdef-0123-456789abcdef ", " 01234567-89ab-cdef-0123-456789abcdef", "0123456789abcdef0123456789abcdef",
    "01234567-89ab-cdef-01234-56789abcdef", "0123456-789ab-cdef-0123-456789abcdef", "g1234567-89ab-cdef-0123-456789abcdef",
    "01234567-g9ab-cdef-0123-456789abcdef", "01234567-89ab-gdef-0123-456789abcdef", "01234567-89ab-cdef-g123-456789abcdef",
    "01234567-89ab-cdef-0123-g56789abcdef", "01234567-89ab-cdef-0123-456789abcdeg", "0x234567-89ab-cdef-0123-456789abcdef",
    "+1234567-89ab-cdef-0123-456789abcdef", "00000000-0000-0000-0000-000000000000", "01234567_89ab_cdef_0123_456789abcdef",
};

static WCHAR wide[64];

static void widen(const char *text) {
    DWORD i = 0;
    do {
        wide[i] = (unsigned char)text[i];
    } while (text[i++] != 0);
}

static void show(const ID *id) {
    int i;
    for (i = 0; i < 16; i++) {
        add_hex(id->bytes[i], 2);
    }
}

static void fill(ID *id) {
    int i;
    for (i = 0; i < 16; i++) {
        id->bytes[i] = 0xAA;
    }
}

static void label(const char *name, DWORD number) {
    add_text(name);
    add_number(number);
    add_text("=");
    SetLastError(MARK);
}

static void result(long got) {
    DWORD error = GetLastError();
    add_number((DWORD)got);
    add_error(error);
    add_text(" ");
    SetLastError(MARK);
}

static void texts(DWORD number, const ID *id) {
    char *narrow = NULL;
    WCHAR *units = NULL;
    DWORD i;
    label("textA.", number);
    result(UuidToStringA(id, &narrow));
    add_text(narrow);
    add_text(" ");
    add_number(HeapSize(GetProcessHeap(), 0, narrow));
    add_text(" ");
    SetLastError(MARK);
    result(RpcStringFreeA(&narrow));
    add_number(narrow != NULL);
    finish();
    label("textW.", number);
    result(UuidToStringW(id, &units));
    for (i = 0; units[i] != 0; i++) {
        add((char)units[i]);
    }
    add_text(" ");
    add_number(HeapSize(GetProcessHeap(), 0, units));
    add_text(" ");
    SetLastError(MARK);
    result(RpcStringFreeW(&units));
    add_number(units != NULL);
    finish();
}

static void from(DWORD number, const char *text) {
    ID id;
    fill(&id);
    label("fromA.", number);
    result(UuidFromStringA(text, &id));
    show(&id);
    finish();
    if (text != NULL) {
        widen(text);
    }
    fill(&id);
    label("fromW.", number);
    result(UuidFromStringW(text == NULL ? NULL : wide, &id));
    show(&id);
    finish();
}

/* 正しい文字列の `at` 番目に全ての字を置く。 */
static void units(DWORD at) {
    char text[40];
    DWORD unit, i;
    ID id;
    for (i = 0; i < 40; i++) {
        text[i] = 0;
    }
    for (i = 0; TEXTS[0][i] != 0; i++) {
        text[i] = TEXTS[0][i];
    }
    label("unitA.", at);
    for (unit = 1; unit < 256; unit++) {
        text[at] = (char)unit;
        fill(&id);
        if (UuidFromStringA(text, &id) == 0) {
            add_hex(unit, 2);
        }
    }
    finish();
    label("unitW.", at);
    widen(TEXTS[0]);
    wide[37] = 0;
    for (unit = 1; unit < 0x10000; unit += unit < 0x180 ? 1 : 0x60) {
        wide[at] = (WCHAR)unit;
        fill(&id);
        if (UuidFromStringW(wide, &id) == 0) {
            add_number(unit);
            add_text(",");
        }
    }
    finish();
}

static void compare(const char *name, DWORD number, ID *left, ID *right) {
    long status = 0x5A5A5A5A;
    label(name, number);
    result(UuidEqual(left, right, &status));
    add_number((DWORD)status);
    finish();
}

static void nil(const char *name, DWORD number, ID *id) {
    long status = 0x5A5A5A5A;
    label(name, number);
    result(UuidIsNil(id, &status));
    add_number((DWORD)status);
    finish();
}

static void create(void) {
    ID first, second;
    long got;
    fill(&first);
    label("create.nil.", 0);
    result(UuidCreateNil(&first));
    show(&first);
    finish();
    label("create.random.", 0);
    result(UuidCreate(&first));
    result(UuidCreate(&second));
    add_number(first.bytes[7] >> 4);
    add_text(" ");
    add_number(first.bytes[8] >> 6);
    add_text(" ");
    add_number((DWORD)UuidEqual(&first, &second, &got));
    finish();
    label("create.sequential.", 0);
    got = UuidCreateSequential(&first);
    add_error(GetLastError());
    add_number(got == 0 || got == 1824);
    add_text(" ");
    add_number(UuidCreateSequential(&second) == got);
    add_text(" ");
    add_number(first.bytes[7] >> 4);
    add_text(" ");
    add_number(first.bytes[8] >> 6);
    add_text(" ");
    /* 時刻の下の語の差と、後ろの 12 バイトが同じこと。 */
    add_number(second.words[0] - first.words[0]);
    add_text(" ");
    add_number(first.words[1] == second.words[1] && first.words[2] == second.words[2] && first.words[3] == second.words[3]);
    finish();
}

void entry(void) {
    ID left, right;
    char *narrow = NULL;
    WCHAR *none = NULL;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("uuid: start\r\n");
    for (i = 0; i < sizeof IDS / sizeof IDS[0]; i++) {
        texts(i, &IDS[i]);
    }
    label("freeA.null.", 0);
    result(RpcStringFreeA(&narrow));
    finish();
    label("freeW.null.", 0);
    result(RpcStringFreeW(&none));
    finish();
    for (i = 0; i < sizeof TEXTS / sizeof TEXTS[0]; i++) {
        from(i, TEXTS[i]);
    }
    from(0xFF, NULL);
    units(0);
    units(8);
    units(14);
    units(35);
    units(36);
    left = IDS[0];
    right = IDS[0];
    compare("equal.same.", 0, &left, &right);
    compare("equal.self.", 0, &left, &left);
    for (i = 0; i < 16; i++) {
        right = IDS[0];
        right.bytes[i] ^= 0x80;
        compare("equal.", i, &left, &right);
        right = IDS[1];
        right.bytes[i] = 1;
        nil("nil.", i, &right);
    }
    right = IDS[1];
    compare("equal.null.", 0, NULL, &right);
    compare("equal.null.", 1, &right, NULL);
    compare("equal.null.", 2, NULL, &left);
    compare("equal.null.", 3, NULL, NULL);
    nil("nil.zero.", 0, &right);
    nil("nil.null.", 0, NULL);
    create();
    put("uuid: end\r\n");
    ExitProcess(42);
}
