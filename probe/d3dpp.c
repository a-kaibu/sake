/* D3DPreprocess の測定: 字句・空白・行の印・マクロ・条件・取り込み・誤りの文。 */
#include "d3dreflect.h"
#include "d3dpp.h"
IMPORT DWORD WINAPI D3DPreprocess(const void *, DWORD, const char *, const void *, void *, void **, void **);
IMPORT const char *WINAPI GetCommandLineA(void);

static const char *const FILES[][2] = {
    {"a.h", "in a\n"}, {"nest.h", "n1\n#include \"a.h\"\nn2 __FILE__ __LINE__\n"}, {"empty.h", ""}, {"once.h", "#pragma once\no\n"},
    {"mac.h", "#define M(x) <x>\n"}, {"cond.h", "#if 1\nq\n"}, {"tail.h", "t"}, {"line.h", "#line 50 \"other\"\nl\n"}, {"dir\\a.h", "one\n"},
    {"dir\\\\a.h", "two\n"}, {"dir/a.h", "three\n"}, {"self.h", "#include \"self.h\"\n"}, {"err.h", "x\n#bogus\n"},
};
static DWORD opens, closes;
static DWORD WINAPI open(void *self, DWORD type, const char *name, const void *parent, const void **data, DWORD *bytes) {
    DWORD i, k;
    (void)self;
    if (opens++ < 6) { say(" <"); hex(type); say(name); hex(parent != NULL); say(">"); }
    for (i = 0; i < sizeof FILES / sizeof FILES[0]; i++) {
        for (k = 0; name[k] != 0 && name[k] == FILES[i][0][k]; k++) {}
        if (name[k] == FILES[i][0][k]) { for (k = 0; FILES[i][1][k] != 0; k++) {} *data = FILES[i][1]; *bytes = k; return 0; }
    }
    return 0x80004005;
}
static DWORD WINAPI shut(void *self, const void *data) { (void)self; (void)data; closes++; return 0; }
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

void entry(void) {
    static const char *const DEFINES[] = {"EXT", "3", "EXT2", "", "EXT3", NULL, "EXT4", "a  b", NULL, NULL};
    const char *line = GetCommandLineA();
    DWORD i, k, from = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; line[i] != 0; i++) { if (line[i] >= '0' && line[i] <= '9') from = from * 10 + line[i] - '0'; else from = 0; }
    for (i = from; i < sizeof SOURCES / sizeof SOURCES[0]; i++) {
        void *code = (void *)0, *errors = (void *)0; DWORD result;
        for (k = 0; SOURCES[i][k] != 0; k++) {}
        hex(i); flush(); opens = closes = 0;
        result = D3DPreprocess(SOURCES[i], k, i % 2 ? "n.hlsl" : NULL, DEFINES, &handler, &code, &errors);
        say(" ->"); hex(result); if (opens) { say(" files"); hex(opens); hex(closes); }
        show_text("\r\n  code", code); show_text("\r\n  errors", errors); say("\r\n"); flush();
    }
    ExitProcess(42);
}
