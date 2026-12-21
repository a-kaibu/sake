/*
 * UTF-16 の名前を完全な名前にする縦断シナリオ (kernel32 の GetFullPathNameW)。Unity 5.6 と mono.dll は、フォルダーと
 * アセンブリの名前を、入れ物の大きさ 0x410 と 0x104、名前の部分の欄の有無の両方で渡す。
 *
 * 名前ごとに、入れ物を 'x' で埋めて呼び、答え・最後のエラー・書いた名前 (今のディレクトリの部分は `<cwd>`)・名前の部分の
 * 位置 (終わりからの単位の数、NULL は N) を書く。大きさを変える行は、書かれたかも書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCH;
IMPORT DWORD WINAPI GetFullPathNameW(const WCH *name, DWORD size, WCH *buffer, WCH **part);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char *buffer);

#define MARK 1234u

static char cwd[300];

static void narrow(const WCH *wide) {
    char buffer[400];
    DWORD i, n = 0, head;
    for (head = 0; cwd[head] != 0 && wide[head] == (unsigned char)cwd[head]; head++) {
    }
    if (cwd[head] != 0) {
        head = 0;
    } else {
        put("<cwd>");
    }
    for (i = head; wide[i] != 0 && n < sizeof buffer - 7; i++) {
        if (wide[i] > ' ' && wide[i] < 0x7F) {
            buffer[n++] = (char)wide[i];
        } else {
            static const char DIGITS[] = "0123456789abcdef";
            buffer[n++] = '%';
            buffer[n++] = DIGITS[wide[i] >> 12];
            buffer[n++] = DIGITS[(wide[i] >> 8) & 15];
            buffer[n++] = DIGITS[(wide[i] >> 4) & 15];
            buffer[n++] = DIGITS[wide[i] & 15];
        }
    }
    buffer[n] = 0;
    put(buffer);
}

static void widen(WCH *wide, const char *text) {
    DWORD i;
    for (i = 0; text[i] != 0; i++) {
        /* `L` はソ (U+30BD)、`^` は絵文字の代理対 (U+1F376)。 */
        if (text[i] == 'L') {
            wide[i] = 0x30BD;
        } else {
            wide[i] = (unsigned char)text[i];
        }
    }
    wide[i] = 0;
}

static void full(const char *text) {
    WCH name[300], buffer[600], *part = (WCH *)4;
    DWORD i, result, error;
    widen(name, text);
    for (i = 0; i < 600; i++) {
        buffer[i] = 'x';
    }
    buffer[599] = 0;
    SetLastError(MARK);
    result = GetFullPathNameW(name, 0x104, buffer, &part);
    error = GetLastError();
    put("full[");
    put(text);
    put("] ");
    if (result == 0) {
        put("zero");
    } else {
        for (i = 0; buffer[i] != 0; i++) {
        }
        put(i == result ? "fits " : "other ");
        narrow(buffer);
        put(" part=");
        if (part == NULL) {
            put("N");
        } else {
            put_hex((DWORD)(&buffer[i] - part));
        }
    }
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void sized(const char *text, DWORD size, DWORD with_part) {
    WCH name[300], buffer[64], *part = (WCH *)4;
    DWORD i, result, error;
    widen(name, text);
    for (i = 0; i < 64; i++) {
        buffer[i] = 'x';
    }
    SetLastError(MARK);
    result = GetFullPathNameW(name, size, size == 0 ? NULL : buffer, with_part ? &part : NULL);
    error = GetLastError();
    put("sized[");
    put(text);
    put("] size=");
    put_hex(size);
    put(" result=");
    put_hex(result);
    put(" error=");
    put_hex(error);
    put(" first=");
    put_hex(buffer[0]);
    if (with_part) {
        put(part == NULL ? " part=N" : part == (WCH *)4 ? " part=kept" : " part=set");
    }
    put("\r\n");
}

static const char *const NAMES[] = {
    "file.dll", "dir\\file.dll", "dir\\", "dir/file.dll", ".\\file.dll", "..", ".", "dir\\..\\file.dll", "dir\\.\\file.dll", "file.dll.", "file.dll ", "file...", "dir.\\file", " file",
    "C:\\dir\\file.dll", "C:\\dir\\Managed", "C:\\dir\\", "C:\\", "C:\\..", "C:\\..\\a", "C:\\a\\..\\..\\b", "C:/dir/file", "C:\\dir\\\\file", "\\dir\\file", "\\", "\\\\server\\share\\file", "\\\\server\\share\\..\\..\\file",
    "\\\\server\\share", "\\\\?\\C:\\dir\\..\\file.", "\\\\.\\C:\\dir\\..\\file.", "C:\\dir\\nul", "nul", "NUL.txt", "con", "com1", "C:\\dir\\aL", "L\\La.dll", "a:b", "a*b", "a?b", "Q:\\dir\\file", "c:\\Dir\\File", "...", "....\\a",
};

void entry(void) {
    WCH empty[1] = {0}, buffer[8] = {'x', 0};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fullpathw: start\r\n");
    GetCurrentDirectoryA(sizeof cwd, cwd);
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        full(NAMES[i]);
    }
    for (i = 0; i < 2; i++) {
        sized("C:\\dir\\file", 0, i);
        sized("C:\\dir\\file", 1, i);
        sized("C:\\dir\\file", 11, i);
        sized("C:\\dir\\file", 12, i);
        sized("C:\\dir\\file", 13, i);
        sized("C:\\dir\\aL", 9, i);
        sized("C:\\dir\\aL", 10, i);
        sized("C:\\dir\\", 40, i);
    }
    SetLastError(MARK);
    line("empty", GetFullPathNameW(empty, 8, buffer, NULL));
    line("empty.error", GetLastError());
    line("empty.first", buffer[0]);
    SetLastError(MARK);
    line("null", GetFullPathNameW(NULL, 8, buffer, NULL));
    line("null.error", GetLastError());
    put("fullpathw: exit\r\n");
    ExitProcess(42);
}
