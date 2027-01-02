/*
 * 初期化ファイルの節の名前の一覧 (kernel32 の GetPrivateProfileSectionNamesA・W と、節を NULL にした
 * GetPrivateProfileStringW)。
 *
 * 各行は 答え・最後のエラー (前に 1234)・入れ物の先頭の 12 単位 (入れ物は前に 0xCCCC / 0xCC で埋める)。
 */
#include "out.h"

typedef unsigned short WCHAR16;

IMPORT DWORD WINAPI GetPrivateProfileSectionNamesA(char *out, DWORD size, LPCSTR file);
IMPORT DWORD WINAPI GetPrivateProfileSectionNamesW(WCHAR16 *out, DWORD size, const WCHAR16 *file);
IMPORT DWORD WINAPI GetPrivateProfileStringW(const WCHAR16 *section, const WCHAR16 *key, const WCHAR16 *fallback,
                                             WCHAR16 *out, DWORD size, const WCHAR16 *file);

#define MARK 1234u
#define ROOM 40
#define SHOWN 12
#define U(text) ((const WCHAR16 *)u"" text)

static WCHAR16 wide[ROOM];
static unsigned char narrow[ROOM];

static void fill(const char *file, const char *start, DWORD size) {
    DWORD written;
    HANDLE handle = CreateFileA(file, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
    WriteFile(handle, start, size, &written, NULL);
    CloseHandle(handle);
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

static void head(const char *kind, const char *name, DWORD got, DWORD error) {
    put(kind);
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
}

static void reset(void) {
    DWORD i;
    for (i = 0; i < ROOM; i++) {
        wide[i] = 0xCCCC;
        narrow[i] = 0xCC;
    }
    SetLastError(MARK);
}

static void show(const char *kind, const char *name, DWORD got, int narrowed) {
    DWORD error = GetLastError(), i;
    head(kind, name, got, error);
    for (i = 0; i < SHOWN; i++) {
        unit(narrowed ? narrow[i] : wide[i]);
    }
    put("\r\n");
}

static void w(const char *name, DWORD size, const WCHAR16 *file) {
    reset();
    show("w.", name, GetPrivateProfileSectionNamesW(wide, size, file), 0);
}

static void a(const char *name, DWORD size, LPCSTR file) {
    reset();
    show("a.", name, GetPrivateProfileSectionNamesA((char *)narrow, size, file), 1);
}

static void s(const char *name, DWORD size, const WCHAR16 *file) {
    reset();
    show("s.", name, GetPrivateProfileStringW(NULL, NULL, U("d"), wide, size, file), 0);
}

static void sizes(const WCHAR16 *file, const char *afile) {
    /* 名前の列は "ab\0c\0" の 5 単位。 */
    w("room", 40, file);
    w("seven", 7, file);
    w("six", 6, file);
    w("five", 5, file);
    w("two", 2, file);
    a("room", 40, afile);
    a("six", 6, afile);
    a("two", 2, afile);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("profnames: start\r\n");
    DeleteFileA(".\\none.ini");
    fill(".\\two.ini", "[ab]\r\nk=1\r\n[c]\r\n", 16);
    fill(".\\dup.ini", "[S]\r\n[S]\r\n", 10);
    fill(".\\empty.ini", "", 0);
    fill(".\\keys.ini", "k=1\r\n", 5);
    fill(".\\mark.ini", "\xFF\xFE[\0a\0b\0]\0\r\0\n\0[\0c\0]\0", 20);
    w("none", 40, U(".\\none.ini"));
    w("none_two", 2, U(".\\none.ini"));
    a("none", 40, ".\\none.ini");
    s("none", 40, U(".\\none.ini"));
    w("empty", 40, U(".\\empty.ini"));
    a("empty", 40, ".\\empty.ini");
    w("keys", 40, U(".\\keys.ini"));
    w("dup", 40, U(".\\dup.ini"));
    w("mark", 40, U(".\\mark.ini"));
    s("two", 40, U(".\\two.ini"));
    sizes(U(".\\two.ini"), ".\\two.ini");
    put("profnames: done\r\n");
    ExitProcess(42);
}
