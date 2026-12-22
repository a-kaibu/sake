/*
 * D3DPreprocess の引数: 呼び手のマクロ・ソースの名前・標準の取り込み (D3D_COMPILE_STANDARD_FILE_INCLUDE)・出力先と大きさ・0 を含む
 * ソース。ファイルの名前が答えに出るので、決まったディレクトリに移ってから測る。
 */
#include "d3dpre.h"

#define PLACE "C:\\d3dpre"

IMPORT BOOL WINAPI SetCurrentDirectoryA(const char *name);

typedef const char *const LIST[];
static LIST NONE = {NULL, NULL};
static LIST TWICE = {"A", "1", "A", "2", NULL, NULL};
static LIST EMPTY = {"", "1", NULL, NULL};
static LIST ODD = {"1x", "1", "A B", "2", "F(x)", "x", "C+", "3", NULL, NULL};
static LIST HALF = {NULL, "1", "A", "1", NULL, NULL};
static LIST LINES = {"A", "1\n2", "B", "// c", "C", "\"open", "D", "#", "E", "/* x", NULL, NULL};
static LIST BUILTIN = {"__LINE__", "1", "defined", "2", "A", "A", "B", "D", "D", "B", NULL, NULL};
static LIST BIG = {"A", "99999999999999999999", NULL, NULL};
static LIST SIX = {"A", "1", "B", "\"x", "C", "/*", NULL, NULL};
static LIST BLANK = {"A", NULL, "B", "", NULL, NULL};

/* ソース・名前・マクロ・取り込み・渡す出力先。 */
static const struct {
    const char *source, *name;
    const void *defines, *include;
    DWORD outs;
} ROWS[] = {
    {"a", NULL, NULL, NULL, 0},
    {"a", NULL, NULL, NULL, 1},
    {"a", NULL, NULL, NULL, 2},
    {"#bogus", NULL, NULL, NULL, 1},
    {"#error x", NULL, NULL, NULL, 1},
    {"#error x", NULL, NULL, NULL, 2},
    {"#error x", NULL, NULL, NULL, 0},
    {"A", NULL, NONE, NULL, 3},
    {"A", NULL, TWICE, NULL, 3},
    {"A", NULL, EMPTY, NULL, 3},
    {"1x A B F(2) C+", NULL, ODD, NULL, 3},
    {"A", NULL, HALF, NULL, 3},
    {"A B C D E z", NULL, LINES, NULL, 3},
    {"__LINE__ A B D\n#if defined(A)\nq\n#endif", NULL, BUILTIN, NULL, 3},
    {"A", "n", BIG, NULL, 3},
    {"b", "n", BIG, NULL, 3},
    {"#include \"real.h\"\nz", NULL, NULL, NULL, 3},
    {"#include \"real.h\"\nz", NULL, NULL, STANDARD, 3},
    {"#include \"real.h\"\nz", "n", NULL, STANDARD, 3},
    {"#include <real.h>\nz", "n", NULL, STANDARD, 3},
    {"#include \"none.h\"\nz", "n", NULL, STANDARD, 3},
    {"#include <none.h>\nz", "n", NULL, STANDARD, 3},
    {"#include \"dir/deep.h\"\nz", "n", NULL, STANDARD, 3},
    {"#include \"dir\\deep.h\"\nz", "n", NULL, STANDARD, 3},
    {"#include \"side.h\"\nz", "dir\\n", NULL, STANDARD, 3},
    {"#include \"side.h\"\nz", "dir/n", NULL, STANDARD, 3},
    {"#include <side.h>\nz", "dir\\n", NULL, STANDARD, 3},
    {"#include \"real.h\"\nz", "dir\\n", NULL, STANDARD, 3},
    {"#include \"../real.h\"\nz", "dir\\n", NULL, STANDARD, 3},
    {"#include \"nothing.h\"\nz", "n", NULL, STANDARD, 3},
    {"#include \"dir\"\nz", "n", NULL, STANDARD, 3},
    {"#include \"\"\nz", "n", NULL, STANDARD, 3},
    {"#line 3 \"dir\\\\q\"\n#include \"side.h\"\nz", "n", NULL, STANDARD, 3},
    {"#include \"C:\\windows\\win.ini.none\"\nz", "n", NULL, STANDARD, 3},
    {"#ifdef A\nA\n#endif\n#if A\nT\n#endif", "n", SIX, NULL, 3},
    {"#include \"two/in.h\"\nz", "one\\n", NULL, STANDARD, 3},
    {"#include \"two\\in.h\"\nz", "n", NULL, STANDARD, 3},
    {"#include \"in.h\"\nz", "one\\n", NULL, STANDARD, 3},
    {"#include \"two/par.h\"\nz", "n", NULL, STANDARD, 3},
    {"#include \"two/par.h\"\nz", "one\\n", NULL, STANDARD, 3},
    {"#include <two/par.h>\nz", "n", NULL, STANDARD, 3},
    {"#include \"last.h\"\nz", "n", NULL, STANDARD, 3},
    {"#include \"in.h\"\nz", "one/two/../n", NULL, STANDARD, 3},
    {"#include \"side.h\"\nz", NULL, NULL, STANDARD, 3},
    {"#include \"side.h\"\nz", "one\\", NULL, STANDARD, 3},
    {"#include \"./side.h\"\n__FILE__", "one\\n", NULL, STANDARD, 3},
    {"#line 1 \"two\\q\"\n#include \"side.h\"\nz", "one\\n", NULL, STANDARD, 3},
    {"#include \"SIDE.H\"\nz", "one\\n", NULL, STANDARD, 3},
    {"#include \"one\"\nz", "n", NULL, STANDARD, 3},
    {"#include \"side.h \"\nz", "n", NULL, STANDARD, 3},
    {"#include \"s*.h\"\nz", "n", NULL, STANDARD, 3},
    {"#include \"nul\"\nz", "n", NULL, STANDARD, 3},
    {"#include \"in.h\"\nz", "C:in\\n", NULL, STANDARD, 3},
    {"#include \"in.h\"\nz", "nodir\\n", NULL, STANDARD, 3},
    {"#include \"in.h\"\nz", "D:\\zz\\dir\\n", NULL, STANDARD, 3},
    {"A B z\n#if A\nq\n#endif", "n", BLANK, NULL, 3},
};

static const struct {
    const char *name, *data;
} PLACED[] = {
    {"real.h", "real\n"},
    {"dir\\deep.h", "deep\n#include \"side.h\"\n"},
    {"dir\\side.h", "side\n"},
    {"side.h", "top side\n"},
    {"nothing.h", ""},
    {"one\\in.h", "one in\n#include \"side.h\"\n"},
    {"one\\side.h", "one side\n"},
    {"two\\in.h", "two in\n#include \"side.h\"\n#include \"only.h\"\n"},
    {"two\\side.h", "two side\n"},
    {"one\\two\\side.h", "deep side\n"},
    {"one\\two\\in.h", "deep in\n#include \"side.h\"\n"},
    {"only.h", "top only\n"},
    {"two\\par.h", "par\n#include \"mine.h\"\n"},
    {"two\\mine.h", "two mine\n"},
    {"one\\last.h", "one last\n"},
};

static void place(const char *name, const char *data) {
    HANDLE file = CreateFileA(name, 0x40000000, 0, NULL, 2, 0x80, NULL);
    DWORD written = 0;
    WriteFile(file, data, length(data), &written, NULL);
    CloseHandle(file);
}

/* 呼び手のマクロの値と名前。 */
static void caller_macros(void) {
    static const char SOURCE[] = "A B Z\n#undef A\nA";
    static const char USES[] = " A a::b ::a 1 + \"s\" defined __LINE__ __FILE__ if A(x) _ $";
    static const char *const VALUES[] = {
        "1\n2",
        " 1",
        "1 ",
        "// c",
        "1 // c",
        "/* c */ 1",
        "#",
        "#x",
        "a ## b",
        "\\",
        "1\\\n2",
        "\"s\"",
        "'a'",
        "'\\n'",
        "A",
        "B",
        "x\ny",
        "\n",
        "\n1",
        "1\n",
        "\r1",
        "(x) x",
        "\"a\nb\"",
        "/* a",
        "\"a",
        "99999999999999999999",
        "#error x",
        "\n#error x",
        "1\n#define Z 9",
        "\n#define Z 9\n",
        "\x81\x82",
        "__LINE__",
        "__FILE__",
        "a::b",
        "1.5.5",
        "'",
        "'\\",
        "\t1\t",
    };
    static const char *const KEYS[] = {
        " A",
        "A ",
        "a::b",
        "::a",
        "1",
        "+",
        "\"s\"",
        "defined",
        "__LINE__",
        "__FILE__",
        "if",
        "A(x)",
        "_",
        "$",
    };
    /* defined という名前のマクロと、条件の中の defined。 */
    static const char *const WITH[][6] = {
        {"defined", "2", NULL},
        {"defined", "", NULL},
        {"defined", "2", "A", "1", NULL},
        {"A", "1", "defined", "2", NULL},
        {"defined", "A", "A", "1", NULL},
        {"A", "defined", NULL},
        {"A", "defined(A)", NULL},
        {"defined", "2", "A", "A", NULL},
    };
    static const char *const CONDITIONS[] = {
        "#if defined(A)\nq\n#else\nr\n#endif",
        "#if defined A\nq\n#else\nr\n#endif",
        "#if defined\nq\n#else\nr\n#endif",
        "#if defined(Z)\nq\n#else\nr\n#endif",
        "#if !defined(A)\nq\n#else\nr\n#endif",
        "#if defined + 1\nq\n#else\nr\n#endif",
        "#ifdef defined\nq\n#endif",
        "defined defined(A)",
        "#if defined == 2\nq\n#else\nr\n#endif",
        "#if defined(A) == 2\nq\n#else\nr\n#endif",
        "#if (defined)\nq\n#else\nr\n#endif",
        "#if 1 defined\nq\n#endif",
        "#if A\nq\n#else\nr\n#endif",
    };
    const char *pair[4] = {"A", NULL, NULL, NULL};
    DWORD i, k;
    for (i = 0; i < SOME(VALUES); i++) {
        pair[1] = VALUES[i];
        say("value");
        hex(i);
        preprocess(SOURCE, sizeof SOURCE - 1, "n", pair, NULL, 3);
    }
    pair[1] = "1";
    for (i = 0; i < SOME(KEYS); i++) {
        pair[0] = KEYS[i];
        say("key ");
        say(KEYS[i]);
        preprocess(USES, sizeof USES - 1, "n", pair, NULL, 3);
    }
    for (i = 0; i < SOME(WITH); i++) {
        for (k = 0; k < SOME(CONDITIONS); k++) {
            say("defined");
            hex(i);
            hex(k);
            preprocess(CONDITIONS[k], length(CONDITIONS[k]), "n", WITH[i], NULL, 3);
        }
    }
}

/* ソースの名前。 */
static void source_names(void) {
    static const char SOURCE[] = "a\n#bogus\n__FILE__";
    static const char *const NAMES[] = {
        "",
        "a",
        "a.hlsl",
        "dir\\a.hlsl",
        "dir/a.hlsl",
        "..\\a",
        "..\\..\\..\\..\\..\\a",
        ".\\a",
        "C:\\x\\a.fx",
        "C:/x/a.fx",
        "c:a.fx",
        "\\x\\a.fx",
        "/x/a.fx",
        "\\\\srv\\share\\a.fx",
        "a b.fx",
        "a\"b",
        "a\nb",
        "a.",
        "a ",
        " a",
        "<memory>",
        "<x>",
        "a*?",
        "\x83\x5c.fx",
        "\xe9.fx",
        "nul",
        "con",
        "dir\\",
        "dir\\\\a",
        "dir\\.\\a",
        "dir\\..\\a",
        "http://x/a",
        "C:",
        "C:\\",
        "a:b",
        "a%sb",
        "Shader@0x1234",
        "Shader@0xABCDEF00,unnamed-(1,2)",
    };
    DWORD i;
    for (i = 0; i < SOME(NAMES); i++) {
        say("name");
        hex(i);
        preprocess(SOURCE, sizeof SOURCE - 1, NAMES[i], NULL, NULL, 3);
    }
}

/* ソースと大きさ。 */
static void sources(void) {
    static const struct {
        const char *what, *source;
        DWORD size;
    } SIZED[] = {
        {"null source", NULL, 0},
        {"null source 4", NULL, 4},
        {"size 0", "abc", 0},
        {"size 1", "abc", 1},
        {"size -1", "abc", 0xFFFFFFFF},
        {"nul", "a\nb\0c\nd", 7},
        {"nul tail", "a\n\0", 3},
        {"nul tail 2", "a\n\0", 4},
        {"nul head", "\0a", 2},
        {"bom", "\357\273\277a b", 6},
        {"bom16", "\377\376a\0b\0", 6},
        {"nul comment", "/*\0*/ a", 7},
        {"nul string", "\"a\0b\" c", 7},
    };
    DWORD i;
    for (i = 0; i < SOME(SIZED); i++) {
        say(SIZED[i].what);
        preprocess(SIZED[i].source, SIZED[i].size, NULL, NULL, NULL, 3);
    }
}

void entry(void) {
    static const char WHOLE[] = "#include \"" PLACE "\\one\\last.h\"\n__FILE__ z";
    static const char *const FOLDERS[] = {"one\\two", "one", "two", "dir"};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CreateDirectoryA(PLACE, NULL);
    SetCurrentDirectoryA(PLACE);
    for (i = SOME(FOLDERS); i-- != 0;) {
        CreateDirectoryA(FOLDERS[i], NULL);
    }
    for (i = 0; i < SOME(PLACED); i++) {
        place(PLACED[i].name, PLACED[i].data);
    }
    caller_macros();
    source_names();
    sources();
    for (i = 0; i < SOME(ROWS); i++) {
        say("row");
        hex(i);
        preprocess(ROWS[i].source, length(ROWS[i].source), ROWS[i].name, ROWS[i].defines, ROWS[i].include, ROWS[i].outs);
    }
    say("whole");
    preprocess(WHOLE, sizeof WHOLE - 1, "n", NULL, STANDARD, 3);
    for (i = 0; i < SOME(PLACED); i++) {
        DeleteFileA(PLACED[i].name);
    }
    for (i = 0; i < SOME(FOLDERS); i++) {
        RemoveDirectoryA(FOLDERS[i]);
    }
    SetCurrentDirectoryA("C:\\");
    RemoveDirectoryA(PLACE);
    flush();
    ExitProcess(42);
}
