/*
 * 初期化ファイルの Unicode の関数 (kernel32 の GetPrivateProfileStringW・GetPrivateProfileIntW・
 * WritePrivateProfileStringW) と、UTF-16・UTF-8 の印を持つファイル。
 *
 * - r.<名前>: 答え・最後のエラー (前に 1234)・入れ物の UTF-16 の単位 (答えの 2 つ先まで。入れ物は前に 0xCCCC で埋める)。
 * - a.<名前>: GetPrivateProfileStringA の同じ形 (バイト)。
 * - n.<名前>: GetPrivateProfileIntW の答えと最後のエラー。
 * - w.<名前>: 書く関数の戻り値・最後のエラー・書いた後のファイルのバイト (ファイルが無ければ `-`)。
 */
#include "out.h"

typedef unsigned short WCHAR16;

IMPORT DWORD WINAPI GetPrivateProfileStringA(LPCSTR section, LPCSTR key, LPCSTR fallback, char *out, DWORD size,
                                             LPCSTR file);
IMPORT BOOL WINAPI WritePrivateProfileStringA(LPCSTR section, LPCSTR key, LPCSTR value, LPCSTR file);
IMPORT DWORD WINAPI GetPrivateProfileStringW(const WCHAR16 *section, const WCHAR16 *key, const WCHAR16 *fallback,
                                             WCHAR16 *out, DWORD size, const WCHAR16 *file);
IMPORT unsigned WINAPI GetPrivateProfileIntW(const WCHAR16 *section, const WCHAR16 *key, int fallback,
                                             const WCHAR16 *file);
IMPORT BOOL WINAPI WritePrivateProfileStringW(const WCHAR16 *section, const WCHAR16 *key, const WCHAR16 *value,
                                              const WCHAR16 *file);

#define MARK 1234u
#define BIG 1024
#define ROOM 40
#define U(text) ((const WCHAR16 *)u"" text)

static char bytes[BIG];
static char shown[BIG * 4];
static WCHAR16 wide[ROOM];
static unsigned char narrow[ROOM];

static void fill(const char *file, const char *start, DWORD size) {
    DWORD written;
    HANDLE handle;
    if (start == NULL) {
        DeleteFileA(file);
        return;
    }
    handle = CreateFileA(file, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
    WriteFile(handle, start, size, &written, NULL);
    CloseHandle(handle);
}

static void dump(const char *file) {
    DWORD got = 0, i, at = 0;
    HANDLE handle = CreateFileA(file, GENERIC_READ, 1u, NULL, OPEN_EXISTING, 0x80u, NULL);
    if (handle == INVALID_HANDLE_VALUE) {
        put(" file=-\r\n");
        return;
    }
    ReadFile(handle, bytes, BIG, &got, NULL);
    CloseHandle(handle);
    for (i = 0; i < got; i++) {
        unsigned char c = (unsigned char)bytes[i];
        if (c >= 0x20 && c < 0x7F && c != '\\') {
            shown[at++] = (char)c;
        } else {
            shown[at++] = '\\';
            if (c == '\r') {
                shown[at++] = 'r';
            } else if (c == '\n') {
                shown[at++] = 'n';
            } else if (c == 0) {
                shown[at++] = '0';
            } else {
                shown[at++] = "0123456789abcdef"[c >> 4];
                shown[at++] = "0123456789abcdef"[c & 15];
            }
        }
    }
    shown[at] = 0;
    put(" file=[");
    put(shown);
    put("]\r\n");
}

static void head(const char *kind, const char *name, DWORD got, DWORD error) {
    put(kind);
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
}

static void unit(DWORD value) {
    char text[6];
    int i;
    text[0] = ' ';
    for (i = 0; i < 4; i++) {
        text[1 + i] = "0123456789abcdef"[(value >> (12 - 4 * i)) & 15];
    }
    text[5] = 0;
    put(text);
}

static void r(const char *name, const WCHAR16 *section, const WCHAR16 *key, const WCHAR16 *fallback, DWORD size,
              const WCHAR16 *file) {
    DWORD i, got, error;
    for (i = 0; i < ROOM; i++) {
        wide[i] = 0xCCCC;
    }
    SetLastError(MARK);
    got = GetPrivateProfileStringW(section, key, fallback, wide, size, file);
    error = GetLastError();
    head("r.", name, got, error);
    for (i = 0; i < got + 2 && i < ROOM; i++) {
        unit(wide[i]);
    }
    put("\r\n");
}

static void a(const char *name, LPCSTR section, LPCSTR key, DWORD size, LPCSTR file) {
    DWORD i, got, error;
    for (i = 0; i < ROOM; i++) {
        narrow[i] = 0xCC;
    }
    SetLastError(MARK);
    got = GetPrivateProfileStringA(section, key, "d", (char *)narrow, size, file);
    error = GetLastError();
    head("a.", name, got, error);
    for (i = 0; i < got + 2 && i < ROOM; i++) {
        unit(narrow[i]);
    }
    put("\r\n");
}

static void n(const char *name, const WCHAR16 *section, const WCHAR16 *key, int fallback, const WCHAR16 *file) {
    unsigned got;
    DWORD error;
    SetLastError(MARK);
    got = GetPrivateProfileIntW(section, key, fallback, file);
    error = GetLastError();
    head("n.", name, got, error);
    put("\r\n");
}

static void w(const char *name, const char *start, DWORD size, const WCHAR16 *section, const WCHAR16 *key,
              const WCHAR16 *value) {
    BOOL got;
    DWORD error;
    fill(".\\w.ini", start, size);
    SetLastError(MARK);
    got = WritePrivateProfileStringW(section, key, value, U(".\\w.ini"));
    error = GetLastError();
    head("w.", name, (DWORD)got, error);
    dump(".\\w.ini");
}

static void wa(const char *name, const char *start, DWORD size, LPCSTR section, LPCSTR key, LPCSTR value) {
    BOOL got;
    DWORD error;
    fill(".\\w.ini", start, size);
    SetLastError(MARK);
    got = WritePrivateProfileStringA(section, key, value, ".\\w.ini");
    error = GetLastError();
    head("w.", name, (DWORD)got, error);
    dump(".\\w.ini");
}

static const char ANSI_INI[] = "[Main]\r\nName=caf\xE9 \x80\r\nNum=42\r\nHex=0x1F\r\nNeg=-3\r\nEmpty=\r\nQ=\"a b\"\r\n"
                               "[Other]\r\nK\xE9=v\r\n";
/* UTF-16LE の印と "[Main]\r\nName=\xE9\x3042z\r\nNum=7\r\n[Two]\r\nk=v\r\n" */
static const WCHAR16 WIDE_INI[] = u"\xFEFF[Main]\r\nName=\x00E9\x3042z\r\nNum=7\r\n[Two]\r\nk=v\r\n";
static const char UTF8_INI[] = "\xEF\xBB\xBF[Main]\r\nName=\xC3\xA9\r\n[Two]\r\nk=v\r\n";
static const char UTF8_LATE[] = "\xEF\xBB\xBF\r\n[Main]\r\nName=\xC3\xA9\r\n";

#define SIZE(text) (sizeof(text) - 1)
#define WSIZE (sizeof(WIDE_INI) - 2)

/* 値 "abcde"、鍵の一覧 "k\0q\0" の入れ物の大きさの境。 */
static const char EDGE_INI[] = "[S]\r\nk=abcde\r\nq=\"5\"\r\n";
static const char NAMES_INI[] = "[S]\r\nA=best\r\n?=mark\r\n";
static const char JUNK_INI[] = "junk\r\nk=early\r\n[S]\r\na=1\r\n";
static const char BIG_ENDIAN_INI[] = "\xFE\xFF\0[\0S\0]\0\r\0\n\0k\0=\0v\0\r\0\n";

static void edges(void) {
    static const char digits[] = "0123456789";
    char label[3];
    DWORD size;
    put("edges\r\n");
    fill(".\\g.ini", EDGE_INI, SIZE(EDGE_INI));
    label[2] = 0;
    for (size = 2; size <= 8; size++) {
        label[0] = 'v';
        label[1] = digits[size];
        r(label, U("S"), U("k"), U("d"), size, U(".\\g.ini"));
        a(label, "S", "k", size, ".\\g.ini");
        label[0] = 'd';
        r(label, U("S"), U("no"), U("abcde"), size, U(".\\g.ini"));
        label[0] = 'k';
        r(label, U("S"), NULL, U("d"), size, U(".\\g.ini"));
        a(label, "S", NULL, size, ".\\g.ini");
    }
    n("quoted", U("S"), U("q"), 7, U(".\\g.ini"));

    fill(".\\n.ini", NAMES_INI, SIZE(NAMES_INI));
    r("full_a", U("S"), U("\xFF21"), U("d"), 20, U(".\\n.ini"));
    r("macron_a", U("S"), U("\x0100"), U("d"), 20, U(".\\n.ini"));
    r("kana_mark", U("S"), U("\x3042"), U("d"), 20, U(".\\n.ini"));
    r("macron_section", U("\x015A"), U("A"), U("d"), 20, U(".\\n.ini"));
    w("macron_replace", NAMES_INI, SIZE(NAMES_INI), U("S"), U("\x0100"), U("new"));
    w("kana_replace", NAMES_INI, SIZE(NAMES_INI), U("S"), U("\x3042"), U("new"));

    fill(".\\j.ini", JUNK_INI, SIZE(JUNK_INI));
    r("junk_value", U("S"), U("a"), U("d"), 20, U(".\\j.ini"));
    r("junk_sections", NULL, NULL, U("d"), 39, U(".\\j.ini"));
    r("junk_empty", U(""), U("k"), U("d"), 20, U(".\\j.ini"));
    w("junk_add", JUNK_INI, SIZE(JUNK_INI), U("S"), U("b"), U("2"));
    w("junk_new", JUNK_INI, SIZE(JUNK_INI), U("T"), U("b"), U("2"));

    fill(".\\b.ini", BIG_ENDIAN_INI, SIZE(BIG_ENDIAN_INI));
    r("big_endian", U("S"), U("k"), U("d"), 20, U(".\\b.ini"));
    r("big_endian_sections", NULL, NULL, U("d"), 39, U(".\\b.ini"));
    w("big_endian_add", BIG_ENDIAN_INI, SIZE(BIG_ENDIAN_INI), U("S"), U("q"), U("\x3042"));

    fill(".\\o.ini", "\xFF\xFE", 2);
    r("bom_only_read", U("S"), U("k"), U("d"), 20, U(".\\o.ini"));
    r("bom_only_sections", NULL, NULL, U("d"), 39, U(".\\o.ini"));
    w("utf16_bare_end", "\xFF\xFE[\0S\0]\0", 8, U("S"), U("k"), U("v"));
    w("utf16_delete", (const char *)WIDE_INI, WSIZE, U("Main"), NULL, NULL);
    w("ansi_bare_end", "[S]", 3, U("S"), U("k"), U("v"));
}

static void reads(const char *kind, const WCHAR16 *file, const char *afile) {
    put(kind);
    put("\r\n");
    r("name", U("Main"), U("Name"), U("d"), 20, file);
    r("cut", U("Main"), U("Name"), U("d"), 4, file);
    r("one", U("Main"), U("Name"), U("d"), 1, file);
    r("missing", U("Main"), U("Nope"), U("def\x00E9  "), 20, file);
    r("missing_cut", U("Main"), U("Nope"), U("default"), 3, file);
    r("nofallback", U("Main"), U("Nope"), NULL, 20, file);
    r("keys", U("Main"), NULL, U("d"), 39, file);
    r("keys_cut", U("Main"), NULL, U("d"), 8, file);
    r("sections", NULL, NULL, U("d"), 39, file);
    r("sections_cut", NULL, NULL, U("d"), 6, file);
    n("num", U("Main"), U("Num"), 5, file);
    n("absent", U("Main"), U("Nope"), 5, file);
    a("name", "Main", "Name", 20, afile);
    a("cut", "Main", "Name", 3, afile);
    a("sections", NULL, NULL, 39, afile);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("profilew: start\r\n");
    fill(".\\a.ini", ANSI_INI, SIZE(ANSI_INI));
    fill(".\\u.ini", (const char *)WIDE_INI, WSIZE);
    fill(".\\e.ini", UTF8_INI, SIZE(UTF8_INI));
    fill(".\\l.ini", UTF8_LATE, SIZE(UTF8_LATE));
    reads("ansi", U(".\\a.ini"), ".\\a.ini");
    n("hex", U("main"), U("HEX"), 5, U(".\\a.ini"));
    n("neg", U("Main"), U("Neg"), 5, U(".\\a.ini"));
    n("empty", U("Main"), U("Empty"), 5, U(".\\a.ini"));
    r("quoted", U("Main"), U("Q"), U("d"), 20, U(".\\a.ini"));
    r("accent_key", U("Other"), U("K\x00E9"), U("d"), 20, U(".\\a.ini"));
    r("kana_key", U("Other"), U("\x3042"), U("d"), 20, U(".\\a.ini"));
    r("kana_default", U("Other"), U("no"), U("\x3042\x00E9"), 20, U(".\\a.ini"));
    r("nofile", U("Main"), U("Name"), U("d\x3042"), 20, U(".\\none.ini"));
    reads("utf16", U(".\\u.ini"), ".\\u.ini");
    reads("utf8", U(".\\e.ini"), ".\\e.ini");
    r("late", U("Main"), U("Name"), U("d"), 20, U(".\\l.ini"));

    w("new", NULL, 0, U("S"), U("k"), U("v\x00E9\x3042\x0100\x20AC"));
    w("new_kana_names", NULL, 0, U("\x3042"), U("\x3044"), U("x"));
    w("replace", ANSI_INI, SIZE(ANSI_INI), U("main"), U("NAME"), U("new"));
    w("add", ANSI_INI, SIZE(ANSI_INI), U("Third"), U("a"), U(" b "));
    w("delete_key", ANSI_INI, SIZE(ANSI_INI), U("Main"), U("Num"), NULL);
    w("delete_section", ANSI_INI, SIZE(ANSI_INI), U("Main"), NULL, NULL);
    w("flush", NULL, 0, NULL, NULL, NULL);
    w("utf16_replace", (const char *)WIDE_INI, WSIZE, U("Main"), U("Name"), U("\x3044\x00E9"));
    w("utf16_add", (const char *)WIDE_INI, WSIZE, U("New"), U("k"), U("\x3044"));
    wa("utf16_ansi", (const char *)WIDE_INI, WSIZE, "Main", "Name", "n\xE9");
    w("utf8_replace", UTF8_INI, SIZE(UTF8_INI), U("Two"), U("k"), U("\x00E9"));
    w("bom_only", "\xFF\xFE", 2, U("S"), U("k"), U("\x3042"));
    w("empty_file", "", 0, U("S"), U("k"), U("\x3042"));

    edges();

    put("profilew: done\r\n");
    ExitProcess(0);
}
