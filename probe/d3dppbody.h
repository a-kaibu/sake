/* D3DPreprocess の測定: 字句・空白・行の印・マクロ・条件・取り込み・誤りの文。 */
#include "d3dreflect.h"
IMPORT DWORD WINAPI D3DPreprocess(const void *, DWORD, const char *, const void *, void *, void **, void **);
IMPORT const char *WINAPI GetCommandLineA(void);

static const char *const FILES[][2] = {
    {"a.h", "in a\n"}, {"nest.h", "n1\n#include \"a.h\"\nn2 __FILE__ __LINE__\n"}, {"empty.h", ""}, {"once.h", "#pragma once\no\n"},
    {"mac.h", "#define M(x) <x>\n"}, {"cond.h", "#if 1\nq\n"}, {"tail.h", "t"}, {"line.h", "#line 50 \"other\"\nl\n"}, {"dir\\a.h", "one\n"},
    {"dir\\\\a.h", "two\n"}, {"dir/a.h", "three\n"}, {"self.h", "#include \"self.h\"\n"}, {"err.h", "x\n#bogus\n"},
    {"nl.h", "\n"}, {"blank.h", "\n\n"}, {"def.h", "#define Q 5\n"}, {"deferr.h", "#define\n"}, {"openstr.h", "\"abc\n"}, {"opencom.h", "/* x"}, {"backslash.h", "a\\"},
    {"endif.h", "#endif\n"}, {"macopen.h", "#define M(x) x\nM("}, {"nestnone.h", "q\n#include \"none.h\"\nr\n"}, {"inif.h", "#if 1\nq\n#else\n"},
    {"msg.h", "#pragma message(\"m\")\n"}, {"warn.h", "#pragma warning(disable:5)\n"}, {"crlf.h", "a\r\nb\r\n"}, {"err2.h", "#error e\n"}, {"nul.h", "a"}, {"empty2.h", "/**/"}, {"strerr.h", "#define S(x) #x\n\nS(a\\)\n"}, {"open2.h", "a \"bc\nd"}, {"num2.h", "a 99999999999999999999\n"}, {"onep.h", "1) w\n"}, {"else.h", "#else\n"}, {"defn.h", "#define Q1 5\n#define Q2 6"}, {"nestnest.h", "#include \"nest.h\"\n#include \"tail.h\""}, {"dir\\\\file.h", "__FILE__\n"}, {"dir\\file.h", "__FILE__\n"},
};
static DWORD opens, closes;
static DWORD WINAPI open(void *self, DWORD type, const char *name, const void *parent, const void **data, DWORD *bytes) {
    DWORD i, k;
    (void)self; (void)data;
#ifdef SHOWN
    if (name[0] == 'f' && name[4] == '2') { *data = NULL; *bytes = 0; return 0x80070005; }
    if (name[0] == 's' && name[1] == 'f') { *data = "sf\n"; *bytes = 3; return 1; }
    if (name[0] == 'L') { *data = "in\n#bogus\n"; *bytes = 10; return 0; }
    if (name[0] == 'n' && name[4] == '0') { *data = NULL; *bytes = 0; return 0; }
#endif
    if (opens++ < 6) { say(" <"); hex(type); say(name); hex(parent != NULL); say(">"); }
    for (i = 0; i < sizeof FILES / sizeof FILES[0]; i++) {
        for (k = 0; name[k] != 0 && name[k] == FILES[i][0][k]; k++) {}
        if (name[k] == FILES[i][0][k]) { for (k = 0; FILES[i][1][k] != 0; k++) {} *data = FILES[i][1]; *bytes = k; return 0; }
    }
    return 0x80004005;
}
static DWORD WINAPI shut(void *self, const void *data) { (void)self; (void)data;
#ifdef SHOWN
    if (closes < 6) { DWORD i; for (i = 0; i < sizeof FILES / sizeof FILES[0]; i++) if (FILES[i][1] == data) { say(" </"); say(FILES[i][0]); say(">"); } }
#endif
    closes++; return 0; }
static void *const TABLE[] = {(void *)open, (void *)shut};
static void *const *handler = TABLE;

static void show_text(const char *what, void *blob) {
    const unsigned char *text; DWORD size, i; char c[2] = {0, 0};
    say(what);
    if (blob == NULL) { say(" none"); return; }
    text = (const unsigned char *)CALL0(blob, 3); size = CALL0(blob, 4); hex(size); say(" |");
    for (i = 0; i < size; i++) {
        if (text[i] == '\n') say("\\n"); else if (text[i] == '\r') say("\\r"); else if (text[i] == 0) say("\\0"); else if (text[i] == '\\') say("\\\\");
        else if (text[i] < 32 || text[i] >= 127) { say("\\x"); hex(text[i]); say(";"); }
        else { c[0] = (char)text[i]; say(c); }
    }
    say("|");
    CALL0(blob, 2);
}

