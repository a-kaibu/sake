/* VerLanguageNameW がすべての言語 ID に返す名前のうち "Language Neutral" でないものを出し、A が違う名前を返すものは並べて書く。
 * 名前の無い ID、上の 16 ビット、NULL の受け取り先、最後のエラーも書く。 */
#define OUT_HELD 65536
#include "out.h"

IMPORT DWORD WINAPI VerLanguageNameA(DWORD id, char *name, DWORD size);
IMPORT DWORD WINAPI VerLanguageNameW(DWORD id, unsigned short *name, DWORD size);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

static char narrow[128];
static unsigned short wide[128];

static void hex4(DWORD value) {
    char text[5];
    DWORD i;
    for (i = 0; i < 4; i++)
        text[i] = "0123456789abcdef"[(value >> (12 - 4 * i)) & 15];
    text[4] = 0;
    put(text);
}

static void character(DWORD c, const char *escape) {
    char one[2];
    one[0] = (char)c;
    one[1] = 0;
    if (c >= 0x20 && c < 0x7F) {
        put(one);
    } else {
        put(escape);
        hex4(c);
    }
}

static void names(void) {
    DWORD i;
    for (i = 0; wide[i] != 0; i++)
        character(wide[i], "\\u");
    for (i = 0; narrow[i] != 0 && (unsigned char)narrow[i] == wide[i]; i++) {
    }
    if (narrow[i] != 0 || wide[i] != 0) {
        put(" | ");
        for (i = 0; narrow[i] != 0; i++)
            character((unsigned char)narrow[i], "\\x");
    }
    put("\r\n");
}

static int neutral(void) {
    static const char NEUTRAL[] = "Language Neutral";
    DWORD i;
    for (i = 0; i < sizeof(NEUTRAL); i++)
        if (wide[i] != (unsigned short)NEUTRAL[i])
            return 0;
    return 1;
}

static void asked(const char *label, DWORD id) {
    DWORD a, w, error;
    for (error = 0; error < 128; error++) {
        narrow[error] = 0x55;
        wide[error] = 0x5555;
    }
    SetLastError(1234);
    a = VerLanguageNameA(id, narrow, 128);
    error = GetLastError();
    put(label);
    put(" a=");
    hex4(a);
    put(" error=");
    hex4(error);
    SetLastError(1234);
    w = VerLanguageNameW(id, wide, 128);
    error = GetLastError();
    put(" w=");
    hex4(w);
    put(" error=");
    hex4(error);
    /* 終わりの 0 の後ろに触れたか。 */
    put(" rest=");
    put(a < 127 && narrow[a + 1] == 0x55 ? "kept" : "written");
    put("/");
    put(w < 127 && wide[w + 1] == 0x5555 ? "kept" : "written");
    put(" ");
    names();
}

/* version.dll も同じ名前を返す。 */
static void from_version(void) {
    typedef DWORD (WINAPI *NameW)(DWORD, unsigned short *, DWORD);
    NameW name = (NameW)GetProcAddress(LoadLibraryA("version.dll"), "VerLanguageNameW");
    put("version ");
    if (!name) {
        put("missing\r\n");
        return;
    }
    narrow[0] = 0;
    wide[0] = 0;
    line("n", name(0x0411, wide, 128));
}

void entry(void) {
    DWORD id;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("verlangids\r\n");
    asked("first", 0x0409);
    asked("neutral", 0);
    asked("again", 0);
    asked("unknown", 0x9999);
    asked("high", 0x00010411);
    asked("high.all", 0xFFFF0409);
    from_version();
    SetLastError(1234);
    line("zero.null", VerLanguageNameA(0x0411, 0, 0));
    line("zero.null.w", VerLanguageNameW(0x0411, 0, 0));
    line("zero.null.error", GetLastError());
    for (id = 0; id <= 0xFFFF; id++) {
        VerLanguageNameW(id, wide, 128);
        if (neutral())
            continue;
        narrow[0] = 0;
        VerLanguageNameA(id, narrow, 128);
        hex4(id);
        put(" ");
        names();
    }
    put("verlangids: end\r\n");
    put_held();
    ExitProcess(42);
}
