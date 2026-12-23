/*
 * プロセスのアトムとグローバルのアトムの、A 版と W 版の縦断シナリオ (kernel32 の AddAtomA/W・FindAtomA/W・GetAtomNameA/W・
 * DeleteAtom・InitAtomTable と、GlobalAddAtomA/W・GlobalFindAtomA/W・GlobalGetAtomNameA/W・GlobalDeleteAtom)。
 *
 * 同じ手順を 4 つの組 (プロセスの A・W、グローバルの A・W) で行う:
 * - 名前: 足す・二度足す・大文字と小文字の違い・探す・消す・消した後。文字の組: 普通、空、255 文字、256 文字、数字だけ、"#" と
 *   10 進 (0 で始まるもの、65535 を超えるもの)、空白のある整数、MAKEINTATOM の 0・7・0xBFFF・0xC000・0xFFFF。
 * - 名前を読む: 大きさ 0・1・3・ちょうど・十分。
 * - A 版で足したものを W 版で探し、プロセスの表とグローバルの表が分かれているか。
 * - InitAtomTable の大きさ 0・37・1000 と、足した後の呼び出し。
 * - グローバルのアトムは user32.dll を読み込む前と後 (読み込む前の Windows は、端末につながらないプロセスとして断る)。
 *
 * 番号は実行ごとに違いうるので、0xC000 以上は "string" と書く (プロセスの表の最初の番号は決まっているので書く)。各呼び出しの前に
 * 最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned short ATOM;
typedef unsigned int UINT;

IMPORT ATOM WINAPI AddAtomA(LPCSTR name);
IMPORT ATOM WINAPI AddAtomW(const WCHAR *name);
IMPORT ATOM WINAPI FindAtomA(LPCSTR name);
IMPORT ATOM WINAPI FindAtomW(const WCHAR *name);
IMPORT UINT WINAPI GetAtomNameA(ATOM atom, char *buffer, int size);
IMPORT UINT WINAPI GetAtomNameW(ATOM atom, WCHAR *buffer, int size);
IMPORT ATOM WINAPI DeleteAtom(ATOM atom);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI InitAtomTable(DWORD size);
IMPORT ATOM WINAPI GlobalAddAtomA(LPCSTR name);
IMPORT ATOM WINAPI GlobalAddAtomW(const WCHAR *name);
IMPORT ATOM WINAPI GlobalFindAtomA(LPCSTR name);
IMPORT ATOM WINAPI GlobalFindAtomW(const WCHAR *name);
IMPORT UINT WINAPI GlobalGetAtomNameA(ATOM atom, char *buffer, int size);
IMPORT UINT WINAPI GlobalGetAtomNameW(ATOM atom, WCHAR *buffer, int size);
IMPORT ATOM WINAPI GlobalDeleteAtom(ATOM atom);

#define MARK 1234u
#define ROOM 300

typedef struct {
    const char *label;
    BOOL wide;
    BOOL global;
} FAMILY;

static const FAMILY FAMILIES[] = {{"local_a", FALSE, FALSE}, {"local_w", TRUE, FALSE}, {"global_a", FALSE, TRUE}, {"global_w", TRUE, TRUE}};

static WCHAR wide_name[ROOM];
static WCHAR got_w[ROOM];
static char got_a[ROOM];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

/* 名前 (上の 16 ビットが 0 なら MAKEINTATOM) を UTF-16 にする。 */
static const WCHAR *widened(LPCSTR name) {
    DWORD i;
    if ((DWORD)name >> 16 == 0) {
        return (const WCHAR *)name;
    }
    for (i = 0; i == 0 || name[i - 1] != 0; i++) {
        wide_name[i] = (unsigned char)name[i];
    }
    return wide_name;
}

static ATOM add(const FAMILY *family, LPCSTR name) {
    const WCHAR *wide = widened(name);
    SetLastError(MARK);
    if (family->global) {
        return family->wide ? GlobalAddAtomW(wide) : GlobalAddAtomA(name);
    }
    return family->wide ? AddAtomW(wide) : AddAtomA(name);
}

static ATOM find(const FAMILY *family, LPCSTR name) {
    const WCHAR *wide = widened(name);
    SetLastError(MARK);
    if (family->global) {
        return family->wide ? GlobalFindAtomW(wide) : GlobalFindAtomA(name);
    }
    return family->wide ? FindAtomW(wide) : FindAtomA(name);
}

static ATOM drop(const FAMILY *family, ATOM atom) {
    SetLastError(MARK);
    return family->global ? GlobalDeleteAtom(atom) : DeleteAtom(atom);
}

static void show(const char *label, ATOM atom) {
    DWORD error = GetLastError();
    put(label);
    put("=");
    if (atom >= 0xC000u && atom != 0xFFFFu) {
        put("string");
    } else {
        put_hex(atom);
    }
    put_value(" error", error);
}

/* 名前を読み、長さ・エラー・書いた文字 (0 と触れていない所は "." と "~") を書く。 */
static void name_of(const FAMILY *family, const char *label, ATOM atom, int size) {
    char shown[2];
    UINT length;
    DWORD error;
    int i;
    for (i = 0; i < ROOM; i++) {
        got_w[i] = 0x7E;
        got_a[i] = '~';
    }
    SetLastError(MARK);
    if (family->global) {
        length = family->wide ? GlobalGetAtomNameW(atom, got_w, size) : GlobalGetAtomNameA(atom, got_a, size);
    } else {
        length = family->wide ? GetAtomNameW(atom, got_w, size) : GetAtomNameA(atom, got_a, size);
    }
    error = GetLastError();
    put(label);
    put_value(" length", length);
    put_value(" error", error);
    put(" text=");
    shown[1] = 0;
    for (i = 0; i < 12; i++) {
        WCHAR unit = family->wide ? got_w[i] : (unsigned char)got_a[i];
        shown[0] = unit == 0 ? '.' : (char)unit;
        put(shown);
    }
    put("\r\n");
}

static void begin(const FAMILY *family, const char *label) {
    put(family->label);
    put(" ");
    put(label);
}

static void lifetime(const FAMILY *family) {
    ATOM first = add(family, "SakeWideAtom");
    ATOM again;
    begin(family, "life");
    show(" add", first);
    again = add(family, "SAKEWIDEATOM");
    show(" again", again);
    put_value(" same", again == first);
    show(" find", find(family, "sakewideatom"));
    put("\r\n");
    begin(family, "");
    name_of(family, "name0", first, 0);
    begin(family, "");
    name_of(family, "name1", first, 1);
    begin(family, "");
    name_of(family, "name5", first, 5);
    begin(family, "");
    name_of(family, "name12", first, 12);
    begin(family, "");
    name_of(family, "name13", first, 13);
    begin(family, "");
    name_of(family, "name_minus", first, -1);
    begin(family, "drop");
    show(" one", drop(family, first));
    show(" find", find(family, "SakeWideAtom"));
    show(" two", drop(family, first));
    show(" find", find(family, "SakeWideAtom"));
    show(" three", drop(family, first));
    put("\r\n");
    begin(family, "");
    name_of(family, "name_dropped", first, 20);
}

static void forms(const FAMILY *family) {
    static char longest[256];
    static char longer[257];
    static const char *const NAMES[] = {
        "#1", "#0", "#01", "#0007", "#49151", "#49152", "#65535", "#65536", "#65537", "#4294967295", "#4294967296", "#4294967303", "#12a", "#", "# 7", "#7 ", "#-7", "#+7", "##7", "7",
        "12345", "65536", " x", "x ", "a\\b", "",
    };
    static const DWORD NUMBERS[] = {0, 1, 7, 0xBFFF, 0xC000, 0xFFFF};
    DWORD i;
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        ATOM atom = add(family, NAMES[i]);
        begin(family, "form [");
        put(NAMES[i]);
        put("]");
        show(" add", atom);
        show(" find", find(family, NAMES[i]));
        if (atom != 0) {
            name_of(family, "", atom, 20);
            drop(family, atom);
        } else {
            put("\r\n");
        }
    }
    for (i = 0; i < sizeof NUMBERS / sizeof NUMBERS[0]; i++) {
        begin(family, "number");
        put_value("", NUMBERS[i]);
        show(" add", add(family, (LPCSTR)NUMBERS[i]));
        show(" find", find(family, (LPCSTR)NUMBERS[i]));
        show(" drop", drop(family, (ATOM)NUMBERS[i]));
        name_of(family, " name", (ATOM)NUMBERS[i], 20);
    }
    for (i = 0; i < 255; i++) {
        longest[i] = longer[i] = 'q';
    }
    longer[255] = 'q';
    longest[255] = longer[256] = 0;
    {
        ATOM atom = add(family, longest);
        begin(family, "long255");
        show(" add", atom);
        name_of(family, " name", atom, ROOM);
        begin(family, "");
        name_of(family, "long255.short", atom, 255);
        drop(family, atom);
    }
    begin(family, "long256");
    show(" add", add(family, longer));
    show(" find", find(family, longer));
    put("\r\n");
}

static void crossing(void) {
    ATOM local = add(&FAMILIES[0], "SakeCross");
    ATOM global;
    ATOM second;
    show("cross local_w", find(&FAMILIES[1], "SakeCross"));
    show(" global_a", find(&FAMILIES[2], "SakeCross"));
    put("\r\n");
    global = add(&FAMILIES[3], "SakeCross");
    show("cross global_a", find(&FAMILIES[2], "SakeCross"));
    put("\r\n");
    drop(&FAMILIES[0], local);
    drop(&FAMILIES[2], global);
    /* プロセスの表の番号は、この前に足したものを全て消してあるので決まる。 */
    local = add(&FAMILIES[0], "SakeFirst");
    second = add(&FAMILIES[1], "SakeSecond");
    put_value("order second_minus_first", (DWORD)(second - local) & 0xFFFFu);
    drop(&FAMILIES[0], local);
    global = add(&FAMILIES[0], "SakeThird");
    put_value(" reused", global == local);
    drop(&FAMILIES[0], second);
    drop(&FAMILIES[0], global);
    put("\r\n");
}

static void tables(void) {
    static const DWORD SIZES[] = {0, 1, 37, 1000};
    DWORD i;
    for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
        DWORD result;
        SetLastError(MARK);
        result = (DWORD)InitAtomTable(SIZES[i]);
        put_value("init", SIZES[i]);
        put_value(" result", result);
        put_value(" error", GetLastError());
        put("\r\n");
    }
}

/* 整数のアトムの名前を短い入れ物へ、300 文字の名前、桁の多い "#10 進"、ASCII でない名前の大文字と小文字。 */
static void late(void) {
    static char longer[301];
    static char digits[202];
    static const WCHAR PAIRS[][2] = {{0xE9, 0xC9}, {0xDF, 0x1E9E}, {0xFF, 0x178}, {0x3B1, 0x391}, {0x3C2, 0x3A3}, {0x430, 0x410}, {0xFF41, 0xFF21}, {0x3042, 0x3041}, {0x3042, 0x30A2}, {0x131, 0x49}, {0x1C6, 0x1C4}, {0x24D0, 0x24B6}};
    DWORD i;
    DWORD k;
    for (i = 0; i < 300; i++) {
        longer[i] = 'q';
    }
    digits[0] = '#';
    for (i = 1; i < 200; i++) {
        digits[i] = '0';
    }
    digits[200] = '7';
    for (i = 0; i < 4; i++) {
        const FAMILY *family = &FAMILIES[i];
        int size;
        for (size = 1; size <= 7; size++) {
            begin(family, "short");
            name_of(family, "", 49151, size);
        }
        begin(family, "long300");
        show(" add", add(family, longer));
        show(" find", find(family, longer));
        put("\r\n");
        begin(family, "digits200");
        show(" add", add(family, digits));
        show(" find", find(family, digits));
        put("\r\n");
    }
    for (i = 0; i < sizeof PAIRS / sizeof PAIRS[0]; i++) {
        put_value("pair", PAIRS[i][0]);
        for (k = 0; k < 2; k++) {
            WCHAR name[2];
            ATOM first;
            name[1] = 0;
            name[0] = PAIRS[i][0];
            SetLastError(MARK);
            first = k ? GlobalAddAtomW(name) : AddAtomW(name);
            show(" add", first);
            name[0] = PAIRS[i][1];
            SetLastError(MARK);
            show(" other", k ? GlobalFindAtomW(name) : FindAtomW(name));
            put_value(" gone", k ? GlobalDeleteAtom(first) : DeleteAtom(first));
        }
        put("\r\n");
    }
    for (k = 0; k < 2; k++) {
        ATOM atom = k ? GlobalAddAtomA("caf\xE9") : AddAtomA("caf\xE9");
        show("ansi add", atom);
        show(" other", k ? GlobalFindAtomA("CAF\xC9") : FindAtomA("CAF\xC9"));
        got_w[3] = 0;
        put_value(" length", k ? GlobalGetAtomNameW(atom, got_w, 20) : GetAtomNameW(atom, got_w, 20));
        put_value(" last", got_w[3]);
        put("\r\n");
    }
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("atomsw: start\r\n");
    {
        ATOM first = AddAtomA("SakeVeryFirst");
        put_value("very_first", first);
        put_value(" drop", DeleteAtom(first));
        put("\r\n");
    }
    put("before user32\r\n");
    lifetime(&FAMILIES[2]);
    lifetime(&FAMILIES[3]);
    forms(&FAMILIES[2]);
    forms(&FAMILIES[3]);
    put_value("user32", LoadLibraryA("user32.dll") != NULL);
    put("\r\n");
    for (i = 0; i < 4; i++) {
        lifetime(&FAMILIES[i]);
        forms(&FAMILIES[i]);
    }
    crossing();
    tables();
    late();
    put("atomsw: end\r\n");
    ExitProcess(42);
}
