#include "d3dppbody.h"

static void run(const char *what, const char *source, DWORD size, const char *name, const void *defines, void *include, int outs) {
    void *code = (void *)0xAAAAAAAA, *errors = (void *)0xAAAAAAAA; DWORD result, error;
    say(what); flush(); opens = closes = 0; SetLastError(0x1234);
    result = D3DPreprocess(source, size, name, defines, include, outs & 1 ? &code : NULL, outs & 2 ? &errors : NULL); error = GetLastError();
    say(" ->"); hex(result); hex(error); if (opens) { say(" files"); hex(opens); hex(closes); }
    if (code == (void *)0xAAAAAAAA) say("\r\n  code kept"); else show_text("\r\n  code", code);
    if (errors == (void *)0xAAAAAAAA) say("\r\n  errors kept"); else show_text("\r\n  errors", errors);
    say("\r\n"); flush();
}
static DWORD span(const char *text) { DWORD i; for (i = 0; text[i] != 0; i++) {} return i; }
#define RUN(source, name, defines, include, outs) run(#source " " #name " " #defines " " #include " " #outs, source, span(source), name, defines, include, outs)
static void file(const char *name, const char *data) { HANDLE h = CreateFileA(name, 0x40000000, 0, NULL, 2, 0x80, NULL); DWORD n; WriteFile(h, data, span(data), &n, NULL); CloseHandle(h); }
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD, char *);
void entry(void) {
    static const char *const NAMES[] = {"", "a", "a.hlsl", "dir\\a.hlsl", "dir/a.hlsl", "..\\a", "..\\..\\..\\..\\..\\a", ".\\a", "C:\\x\\a.fx", "C:/x/a.fx", "c:a.fx", "\\x\\a.fx", "/x/a.fx", "\\\\srv\\share\\a.fx", "a b.fx", "a\"b", "a\nb", "a.", "a ", " a", "<memory>", "<x>", "a*?", "\x83\x5c.fx", "\xe9.fx", "nul", "con", "dir\\", "dir\\\\a", "dir\\.\\a", "dir\\..\\a", "http://x/a", "C:", "C:\\", "a:b", "a%sb", "Shader@0x1234", "Shader@0xABCDEF00,unnamed-(1,2)"};
    static const char *const NONE[] = {NULL, NULL}, *const TWICE[] = {"A", "1", "A", "2", NULL, NULL}, *const EMPTY[] = {"", "1", NULL, NULL}, *const ODD[] = {"1x", "1", "A B", "2", "F(x)", "x", "C+", "3", NULL, NULL};
    static const char *const HALF[] = {NULL, "1", "A", "1", NULL, NULL}, *const LINES[] = {"A", "1\n2", "B", "// c", "C", "\"open", "D", "#", "E", "/* x", NULL, NULL}, *const BUILTIN[] = {"__LINE__", "1", "defined", "2", "A", "A", "B", "D", "D", "B", NULL, NULL};
    static const char *const BIG[] = {"A", "99999999999999999999", NULL, NULL};
    static const char NUL[] = "a\nb\0c\nd", TAIL[] = "a\n\0", HEAD[] = "\0a";
    char here[260]; DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GetCurrentDirectoryA(260, here); say(here); say("\r\n");
    CreateDirectoryA("dir", NULL); file("real.h", "real\n"); file("dir\\deep.h", "deep\n#include \"side.h\"\n"); file("dir\\side.h", "side\n"); file("side.h", "top side\n"); file("nothing.h", "");
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) { hex(i); run(" name", "a\n#bogus\n__FILE__", 19, NAMES[i], NULL, NULL, 3); }
    RUN("a", NULL, NULL, NULL, 0); RUN("a", NULL, NULL, NULL, 1); RUN("a", NULL, NULL, NULL, 2); RUN("#bogus", NULL, NULL, NULL, 1); RUN("#error x", NULL, NULL, NULL, 1); RUN("#error x", NULL, NULL, NULL, 2); RUN("#error x", NULL, NULL, NULL, 0);
    run("null source", NULL, 0, NULL, NULL, NULL, 3); run("null source 4", NULL, 4, NULL, NULL, NULL, 3); run("size 0", "abc", 0, NULL, NULL, NULL, 3); run("size 1", "abc", 1, NULL, NULL, NULL, 3); run("size -1", "abc", 0xFFFFFFFF, NULL, NULL, NULL, 2);
    run("nul", NUL, 7, NULL, NULL, NULL, 3); run("nul tail", TAIL, 3, NULL, NULL, NULL, 3); run("nul tail 2", TAIL, 4, NULL, NULL, NULL, 3); run("nul head", HEAD, 2, NULL, NULL, NULL, 3); run("bom", "\xef\xbb\xbf" "a b", 6, NULL, NULL, NULL, 3); run("bom16", "\xff\xfe" "a\0b\0", 6, NULL, NULL, NULL, 3);
    run("nul comment", "/*\0*/ a", 7, NULL, NULL, NULL, 3); run("nul string", "\"a\0b\" c", 7, NULL, NULL, NULL, 3);
    RUN("A", NULL, NONE, NULL, 3); RUN("A", NULL, TWICE, NULL, 3); RUN("A", NULL, EMPTY, NULL, 3); RUN("1x A B F(2) C+", NULL, ODD, NULL, 3); RUN("A", NULL, HALF, NULL, 3); RUN("A B C D E z", NULL, LINES, NULL, 3); RUN("__LINE__ A B D\n#if defined(A)\nq\n#endif", NULL, BUILTIN, NULL, 3); RUN("A", "n", BIG, NULL, 3); RUN("b", "n", BIG, NULL, 3);
    RUN("#include \"real.h\"\nz", NULL, NULL, NULL, 3); RUN("#include \"real.h\"\nz", NULL, NULL, (void *)1, 3); RUN("#include \"real.h\"\nz", "n", NULL, (void *)1, 3); RUN("#include <real.h>\nz", "n", NULL, (void *)1, 3); RUN("#include \"none.h\"\nz", "n", NULL, (void *)1, 3); RUN("#include <none.h>\nz", "n", NULL, (void *)1, 3);
    RUN("#include \"dir/deep.h\"\nz", "n", NULL, (void *)1, 3); RUN("#include \"dir\\deep.h\"\nz", "n", NULL, (void *)1, 3); RUN("#include \"side.h\"\nz", "dir\\n", NULL, (void *)1, 3); RUN("#include \"side.h\"\nz", "dir/n", NULL, (void *)1, 3); RUN("#include <side.h>\nz", "dir\\n", NULL, (void *)1, 3); RUN("#include \"real.h\"\nz", "dir\\n", NULL, (void *)1, 3); RUN("#include \"../real.h\"\nz", "dir\\n", NULL, (void *)1, 3);
    RUN("#include \"nothing.h\"\nz", "n", NULL, (void *)1, 3); RUN("#include \"dir\"\nz", "n", NULL, (void *)1, 3); RUN("#include \"\"\nz", "n", NULL, (void *)1, 3); RUN("#line 3 \"dir\\\\q\"\n#include \"side.h\"\nz", "n", NULL, (void *)1, 3); RUN("#include \"C:\\windows\\win.ini.none\"\nz", "n", NULL, (void *)1, 3);
    ExitProcess(42);
}
