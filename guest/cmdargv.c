/*
 * コマンドラインを引数に分ける縦断シナリオ (shell32 の CommandLineToArgvW)。Unity 5.6 は GetCommandLineW の答えを渡す。
 *
 * 選んだ文字列と、`a` `"` `\` 空白 の 4 字を長さ 0 から 5 まで並べた全ての文字列 (1365 個) について、一つごとに一行
 * `<文字列> -> <数> <引数>|<引数>|...` を書く。長さ 1 以上の格子は、そのままと、頭に `x ` (実行ファイルの名前) を置いた
 * ものの二通り。最後のエラーは呼ぶ前に 1234 にし、変われば ` !<値>` を足す。空の文字列の答えは自分の実行ファイルの
 * 名前なので、GetModuleFileNameW と同じかを書く。空白は `_`、タブは `t` でなく `%`、改行は `$` で書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCH;
IMPORT WCH **WINAPI CommandLineToArgvW(const WCH *line, int *count);
IMPORT DWORD WINAPI GetModuleFileNameW(HANDLE module, WCH *name, DWORD size);
IMPORT LPVOID WINAPI LocalFree(LPVOID block);
IMPORT DWORD WINAPI LocalSize(LPVOID block);

#define MARK 1234u

static char text[65536];
static DWORD used;

static void flush(void) {
    DWORD written;
    WriteFile(out, text, used, &written, NULL);
    used = 0;
}

static void ch(char c) {
    if (used == sizeof text) {
        flush();
    }
    text[used++] = c;
}

static void str(const char *s) {
    while (*s != 0) {
        ch(*s++);
    }
}

static void unit(WCH c) {
    if (c == ' ') {
        ch('_');
    } else if (c == '\t') {
        ch('%');
    } else if (c == '\n') {
        ch('$');
    } else if (c > ' ' && c < 0x7F) {
        ch((char)c);
    } else {
        ch('?');
    }
}

static void wide(const WCH *s) {
    while (*s != 0) {
        unit(*s++);
    }
}

static void number(DWORD value) {
    int i;
    for (i = 28; i >= 0; i -= 4) {
        DWORD nibble = (value >> i) & 0xF;
        ch((char)(nibble < 10 ? '0' + nibble : 'a' + nibble - 10));
    }
}

static void split(const WCH *line_text) {
    int count = -1, i;
    DWORD error;
    WCH **args;
    SetLastError(MARK);
    args = CommandLineToArgvW(line_text, &count);
    error = GetLastError();
    wide(line_text);
    str(" -> ");
    if (args == NULL) {
        str("NULL");
    } else {
        ch((char)('0' + count));
        ch(' ');
        for (i = 0; i < count; i++) {
            wide(args[i]);
            ch('|');
        }
        if (args[count] != NULL) {
            str(" open");
        }
        LocalFree(args);
    }
    if (error != MARK) {
        str(" !");
        number(error);
    }
    str("\r\n");
}

static void narrow(const char *s) {
    WCH buffer[256];
    DWORD i = 0;
    do {
        buffer[i] = (unsigned char)s[i];
    } while (s[i++] != 0);
    split(buffer);
}

static const char *const EXTRA[] = {
    "\"C:\\dir name\\VBB.exe\"", "\"C:\\dir name\\VBB.exe\" ", "C:\\dir\\VBB.exe -force-d3d9 -screen-width 640",
    "\"C:\\dir name\\VBB.exe\"-x y", "x \"a b\" c", "x a\\\\\\\"b c", "x a\\\\\"b c\" d", "x \"\"\"a b\"\"\" c", "x\ta\tb", "x\na\nb", "x a\nb",
    "x \"a\"\"b\" c", "x \"a\"\"\"b c", "x \"a\"\"\"\"b c", " x y", "\tx y", "x  y  ", "x \\\\server\\share\\", "\"x\\\"y\" z", "x \"\"", "x \"", "x \"a",
};

void entry(void) {
    static const char SYMBOLS[4] = {'a', '"', '\\', ' '};
    WCH buffer[16], own[300], empty[1] = {0};
    WCH **args;
    int count = -1;
    DWORD i, length_now, total, n, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    str("cmdargv: start\r\n");
    GetModuleFileNameW(NULL, own, 300);
    SetLastError(MARK);
    args = CommandLineToArgvW(empty, &count);
    str("empty.error=");
    number(GetLastError());
    str(" count=");
    number((DWORD)count);
    for (i = 0; args != NULL && own[i] != 0 && args[0][i] == own[i]; i++) {
    }
    str(args != NULL && own[i] == 0 && args[0][i] == 0 ? " own\r\n" : " other\r\n");
    count = -1;
    SetLastError(MARK);
    args = CommandLineToArgvW(empty, NULL);
    str("nocount=");
    number(args == NULL);
    str(" error=");
    number(GetLastError());
    str("\r\n");
    for (i = 0; i < sizeof EXTRA / sizeof EXTRA[0]; i++) {
        narrow(EXTRA[i]);
    }
    total = 1;
    for (length_now = 1; length_now <= 5; length_now++) {
        total *= 4;
        for (n = 0; n < total; n++) {
            DWORD rest = n;
            buffer[0] = 'x';
            buffer[1] = ' ';
            for (k = 0; k < length_now; k++) {
                buffer[2 + k] = (unsigned char)SYMBOLS[rest % 4];
                rest /= 4;
            }
            buffer[2 + length_now] = 0;
            split(&buffer[2]);
            split(buffer);
        }
    }
    str("cmdargv: exit\r\n");
    flush();
    ExitProcess(42);
}
