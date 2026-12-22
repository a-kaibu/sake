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
    static const char *const VALUES[] = {"1\n2", " 1", "1 ", "// c", "1 // c", "/* c */ 1", "#", "#x", "a ## b", "\\", "1\\\n2", "\"s\"", "'a'", "'\\n'", "A", "B", "x\ny", "\n", "\n1", "1\n", "\r1", "(x) x", "\"a\nb\"", "/* a", "\"a", "99999999999999999999", "#error x", "\n#error x", "1\n#define Z 9", "\n#define Z 9\n", "\x81\x82", "__LINE__", "__FILE__", "a::b", "1.5.5", "'", "'\\", "\t1\t"};
    const char *pair[4] = {"A", NULL, NULL, NULL}; const char *six[8] = {"A", "1", "B", "\"x", "C", "/*", NULL, NULL};
    static const char *const OTHER[] = {"D:\\zz\\dir\\n", NULL}; char here[260]; DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof VALUES / sizeof VALUES[0]; i++) { pair[1] = VALUES[i]; hex(i); run(" value", "A B Z\n#undef A\nA", 18, "n", pair, NULL, 3); }
    RUN("#ifdef A\nA\n#endif\n#if A\nT\n#endif", "n", six, NULL, 3);
    pair[1] = "1"; { static const char *const KEYS[] = {" A", "A ", "a::b", "::a", "1", "+", "\"s\"", "defined", "__LINE__", "__FILE__", "if", "A(x)", "_", "$"}; for (i = 0; i < sizeof KEYS / sizeof KEYS[0]; i++) { pair[0] = KEYS[i]; say(KEYS[i]); run(" key", " A a::b ::a 1 + \"s\" defined __LINE__ __FILE__ if A(x) _ $", 58, "n", pair, NULL, 3); } }
    GetCurrentDirectoryA(260, here); CreateDirectoryA("one", NULL); CreateDirectoryA("two", NULL); CreateDirectoryA("one\\two", NULL);
    file("one\\in.h", "one in\n#include \"side.h\"\n"); file("one\\side.h", "one side\n"); file("two\\in.h", "two in\n#include \"side.h\"\n#include \"only.h\"\n"); file("two\\side.h", "two side\n"); file("side.h", "top side\n"); file("one\\two\\side.h", "deep side\n"); file("one\\two\\in.h", "deep in\n#include \"side.h\"\n"); file("only.h", "top only\n"); file("two\\par.h", "par\n#include \"mine.h\"\n"); file("two\\mine.h", "two mine\n"); file("one\\last.h", "one last\n");
    RUN("#include \"two/in.h\"\nz", "one\\n", NULL, (void *)1, 3); RUN("#include \"two\\in.h\"\nz", "n", NULL, (void *)1, 3); RUN("#include \"in.h\"\nz", "one\\n", NULL, (void *)1, 3); RUN("#include \"two/par.h\"\nz", "n", NULL, (void *)1, 3); RUN("#include \"two/par.h\"\nz", "one\\n", NULL, (void *)1, 3); RUN("#include <two/par.h>\nz", "n", NULL, (void *)1, 3); RUN("#include \"last.h\"\nz", "n", NULL, (void *)1, 3); RUN("#include \"in.h\"\nz", "one/two/../n", NULL, (void *)1, 3);
    RUN("#include \"side.h\"\nz", NULL, NULL, (void *)1, 3); RUN("#include \"side.h\"\nz", "one\\", NULL, (void *)1, 3); RUN("#include \"./side.h\"\n__FILE__", "one\\n", NULL, (void *)1, 3); RUN("#line 1 \"two\\q\"\n#include \"side.h\"\nz", "one\\n", NULL, (void *)1, 3); RUN("#include \"SIDE.H\"\nz", "one\\n", NULL, (void *)1, 3); RUN("#include \"one\"\nz", "n", NULL, (void *)1, 3); RUN("#include \"side.h \"\nz", "n", NULL, (void *)1, 3); RUN("#include \"s*.h\"\nz", "n", NULL, (void *)1, 3);
    RUN("#include \"nul\"\nz", "n", NULL, (void *)1, 3); RUN("#include \"in.h\"\nz", "C:in\\n", NULL, (void *)1, 3); RUN("#include \"in.h\"\nz", "nodir\\n", NULL, (void *)1, 3); RUN("#include \"in.h\"\nz", OTHER[0], NULL, (void *)1, 3);
    { char whole[300]; DWORD k = 0; static const char TAIL2[] = "\\one\\last.h\"\n__FILE__ z"; for (i = 0; i < 10; i++) whole[k++] = "#include \""[i]; for (i = 0; here[i] != 0; i++) whole[k++] = here[i]; for (i = 0; TAIL2[i] != 0; i++) whole[k++] = TAIL2[i]; run("whole", whole, k, "n", NULL, (void *)1, 3); }
    ExitProcess(42);
}
