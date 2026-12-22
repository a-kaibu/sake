/*
 * GetFullPathNameA の、名前の書き方の全て: 5 種の文字の長さ 4 までの全ての並びと、装置・ドライブ・UNC・\\?\ の名前、
 * 入れ物の大きさの境目、長い名前。長さ・名前の部分の位置・最後のエラー・答えを書く。
 */
#include "d3dreflect.h"

IMPORT DWORD WINAPI GetFullPathNameA(const char *name, DWORD size, char *buffer, char **part);
IMPORT BOOL WINAPI SetCurrentDirectoryA(const char *name);

#define SOME(list) (sizeof list / sizeof list[0])

static char buffer[70000];
static char typed[70000];

static void visible(const char *text, DWORD size) {
    char one[2] = {0, 0};
    DWORD i;
    for (i = 0; i < size; i++) {
        if (text[i] < 32) {
            say("{");
            hex((unsigned char)text[i]);
            say("}");
        } else {
            one[0] = text[i];
            say(one);
        }
    }
}

/* 名前 `name` を大きさ `size` の入れ物で調べる。 */
static void ask(const char *what, DWORD size) {
    char *part = (char *)0xAAAAAAAAu;
    DWORD result, error, i;
    for (i = 0; i < 40; i++) {
        buffer[i] = '#';
    }
    SetLastError(0x1234);
    result = GetFullPathNameA(what, size, buffer, &part);
    error = GetLastError();
    hex(result);
    if (error != 0x1234) {
        say(" !");
        hex(error);
    }
    if (part == (char *)0xAAAAAAAAu) {
        say(" kept");
    } else if (part == NULL) {
        say(" null");
    } else {
        hex((DWORD)(part - buffer));
    }
    say(" ");
    if (result < size && result != 0) {
        visible(buffer, result < 60 ? result : 60);
        if (buffer[result] != 0) {
            say(" open");
        }
    } else {
        visible(buffer, buffer[0] == '#' ? 1 : length(buffer));
    }
    say("\r\n");
}

/* `letters` の文字の、長さ `most` までの全ての並び。 */
static void grid(const char *letters, DWORD most) {
    DWORD base = length(letters), size, at, code, i;
    for (size = 0, at = 1; size <= most; size++, at *= base) {
        for (code = 0; code < at; code++) {
            DWORD rest = code;
            for (i = 0; i < size; i++, rest /= base) {
                typed[i] = letters[rest % base];
            }
            typed[size] = 0;
            visible(typed, size);
            say(" ->");
            ask(typed, sizeof buffer);
        }
    }
}

/* `typed` の `at` 文字目から `piece` を置く。 */
static void name_piece(DWORD at, const char *piece) {
    for (; *piece != 0; piece++) {
        typed[at++] = *piece;
    }
}

static void row(const char *what) {
    say(what);
    say(" ->");
    ask(what, sizeof buffer);
}

void entry(void) {
    static const char *const NAMES[] = {
        "C:", "c:", "C:a", "c:a", "C:\\", "c:\\a", "C:..", "C:.", "C:/a/../b", "D:", "D:a", "d:\\a", "D:\\..\\a", "Z:x", "1:a", "::a", "a:b", "ab:c",
        "C:a:b", "C:\\a:b\\c", "\\a:b", "\\\\srv\\share\\a.fx", "\\\\srv\\share", "\\\\srv\\share\\", "\\\\srv\\share\\..\\a", "\\\\srv\\share\\a\\..\\..\\..\\b",
        "\\\\srv", "\\\\srv\\", "\\\\srv\\..\\a", "//srv/share/./a//b", "\\\\\\a\\b\\c", "\\\\.\\a", "\\\\.\\", "\\\\.", "\\\\.\\a\\..\\b", "\\\\.\\a\\..\\..\\b", "\\\\?\\", "\\\\?",
        "\\\\?\\C:\\a\\..\\b", "\\\\?\\C:\\a\\.\\b.", "\\\\?\\a/b", "//?/C:/a", "\\??\\C:\\a", "\\\\?\\UNC\\s\\t\\..\\u", "nul", "NUL", "Nul.txt", "nul.", "nul ", "nul:", "nul:a", "nul .txt", "dir\\nul",
        "dir\\nul.txt", "C:nul", "C:\\nul", "\\nul", "./nul", "con", "aux", "prn", "com1", "COM9", "com0", "com10", "com1:", "lpt1", "lpt9.x", "lpt0", "conin$", "CONOUT$", "conin$.txt", "conin",
        "clock$", "com\262", "com\271", "com\263", "nul\\", "nul\\a", "nul..", " nul", "nul::", "nul: ", "a*?", "a\"b<>|", "a\nb", "a\tb", "a ", " a", "a.b.", "a. .", "a .\\b", "a.\\b", "a..\\b", "a...\\b", "a \\b",
        "a. \\b", "...\\b", " \\b", ". \\b", ".. \\b", "...", "....", "a\\...", "a\\ ", "a\\. ", "a\\.. ", "a\\ .", "a/", "a//", "a\\\\b", "a\\/b", "..\\..\\..\\..\\a", "../a", "sub\\..", "a\\..\\", "<memory>",
        "\351.fx", "\203\\.fx", "http://x/a", "~", "C:\\Progra~1\\a", "a%b", "C:\\a\\b\\c\\..\\..\\d.txt",
        "con.", "con ", "con:", "con. :", "con.txt", "C:con", "D:con", "C:\\con", "dir\\con", "./con", "\\con", "/con", "C:com1", "com1.", "com1 :", "com1::", "com1:x", "dir\\com1", "dir\\conin$", "C:conin$", "conin$ ", "conin$:", "conin$.",
        "D:nul", "1:nul", "D:\\nul", "dir/nul", "dir\\nul:", "dir\\nul.", "dir\\nul ", "dir\\nul..", "dir\\nul:a", "dir\\nul.a:", "a:nul", "nul.:", "nul :", "nul:.", "nul . :", "nul: :", "nul.a", "nul. a", "nul .", "nul. .", ":nul", "nul/..", "x.nul",
        "\\\\srv\\share\\nul", "\\\\srv\\nul", "\\\\nul", "\\\\.\\nul", "\\\\?\\nul", "\\\\?\\C:\\nul", "\\\\.\\con", "\\\\.\\nul.", "\\\\.x", "\\\\?x\\a", "\\\\. ", "\\\\.. ", "\\\\.\\..", "\\\\?\\ ", "\\\\a\\b.", "\\\\a.", "\\\\a\\b \\c", "\\\\a.\\b.\\c", "\\\\ ", "\\\\a\\ ",
        "C: ", "C:.\\", "C:a.", "C: a", "D: ", "D:.", "D:..", "D:\\", "\\ ", "\\.", "\\..", "\\.\\", "/", "\\", "\\\\", "\\\\\\", "\\\\\\\\", "C:\\\\\\a", "C:\\.", "C:\\..", "C:\\ ", "c:..", "   ", " ", ". ", ".. ", " .", " ..", ".\\", "..\\",
    };
    static const DWORD SIZES[] = {0, 1, 5, 11, 12, 13, 14, 260};
    static const DWORD LONG[] = {200, 247, 248, 249, 250, 251, 252, 259, 260, 261, 300, 1000, 32000, 32750, 32754, 32755, 32756, 32757, 32758, 32759, 32760, 32766, 32767, 32768, 60000};
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CreateDirectoryA("C:\\fp", NULL);
    CreateDirectoryA("C:\\fp\\sub", NULL);
    SetCurrentDirectoryA("C:\\fp\\sub");
    grid("a.\\: ", 4);
    grid("a./", 3);
    for (i = 0; i < SOME(NAMES); i++) {
        row(NAMES[i]);
    }
    for (i = 0; i < SOME(SIZES); i++) {
        say("size");
        hex(SIZES[i]);
        ask("a\\b", SIZES[i]);
    }
    for (i = 0; i < SOME(LONG); i++) {
        for (k = 0; k < LONG[i]; k++) {
            typed[k] = 'y';
        }
        typed[LONG[i]] = 0;
        say("long");
        hex(LONG[i]);
        ask(typed, sizeof buffer);
        typed[1] = '\\';
        say("long 260");
        ask(typed, 260);
    }
    for (i = 0; i < SOME(LONG); i++) {
        for (k = 0; k + 5 <= LONG[i]; k += 5) {
            name_piece(k, "a\\..\\");
        }
        for (; k < LONG[i]; k++) {
            typed[k] = 'z';
        }
        typed[LONG[i]] = 0;
        say("folded");
        hex(LONG[i]);
        ask(typed, 260);
        name_piece(0, "C:\\y\\");
        say("folded absolute");
        ask(typed, 260);
        for (k = 3; k < LONG[i]; k++) {
            typed[k] = 'y';
        }
        say("absolute");
        ask(typed, sizeof buffer);
    }
    say("no part");
    hex(GetFullPathNameA("a", 260, buffer, NULL));
    say("\r\nno buffer");
    hex(GetFullPathNameA("a", 0, NULL, NULL));
    say("\r\n");
    SetCurrentDirectoryA("C:\\");
    row("a");
    row("..");
    row("");
    row("C:");
    RemoveDirectoryA("C:\\fp\\sub");
    RemoveDirectoryA("C:\\fp");
    flush();
    say("null");
    SetLastError(0x1234);
    hex(GetFullPathNameA(NULL, 260, buffer, NULL));
    hex(GetLastError());
    say("\r\n");
    flush();
    ExitProcess(42);
}
