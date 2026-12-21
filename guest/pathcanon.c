/*
 * パスの `.` と `..` を畳む縦断シナリオ (shlwapi の PathCanonicalizeW)。Unity 5.6 は自分の実行ファイルの名前を渡す。
 *
 * 5 つの字 (`a` `\` `/` `:` `.`) を長さ 0 から 5 まで並べた全ての文字列 (3906 個) と、選んだ文字列 (頭が `C:\`・`\\s\s`・
 * `\\?\` のものなど) について、一つごとに一行 `<文字列> -> <答え> <結果>` を書く。最後のエラーは呼ぶ前に 1234 にし、変われば
 * ` !<値>` を足す。結果の入れ物は 'x' で埋めてから渡す。長い名前は `#<数>` (`a` をその数だけ) で作り、結果の長さだけを書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCH;
IMPORT BOOL WINAPI PathCanonicalizeW(WCH *result, const WCH *path);

#define MARK 1234u
#define SIZE 700u

static char text[65536];
static DWORD used;
static WCH result_text[SIZE];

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

static void wide(const WCH *s) {
    while (*s != 0) {
        ch(*s == ' ' ? '_' : *s < 0x7F ? (char)*s : '?');
        s++;
    }
}

static void number(DWORD value) {
    int i;
    for (i = 28; i >= 0; i -= 4) {
        DWORD nibble = (value >> i) & 0xF;
        ch((char)(nibble < 10 ? '0' + nibble : 'a' + nibble - 10));
    }
}

static void fold(const WCH *path, DWORD brief) {
    DWORD i, error;
    BOOL ok;
    for (i = 0; i < SIZE; i++) {
        result_text[i] = 'x';
    }
    result_text[SIZE - 1] = 0;
    SetLastError(MARK);
    ok = PathCanonicalizeW(result_text, path);
    error = GetLastError();
    if (!brief) {
        wide(path);
    }
    str(" -> ");
    ch((char)('0' + ok));
    ch(' ');
    if (brief) {
        for (i = 0; result_text[i] != 0; i++) {
        }
        number(i);
    } else {
        for (i = 0; i < 8 && result_text[i] == 'x'; i++) {
        }
        if (i == 8) {
            str("untouched");
        } else {
            wide(result_text);
        }
    }
    if (error != MARK) {
        str(" !");
        number(error);
    }
    str("\r\n");
}

static const char *const HEADS[] = {"C:\\", "C:", "\\\\s\\t\\", "\\\\s\\t", "\\\\?\\", "\\\\?\\C:\\", "\\\\?\\UNC\\s\\t\\", "\\\\.\\", "b\\c\\", "\\b\\", "C:/", " "};
static const char *const TAILS[] = {
    "", "a", "a\\", "a\\b", "a\\.", "a\\.\\", "a\\.\\b", "a\\..", "a\\..\\", "a\\..\\b", "a\\b\\..", "a\\b\\..\\", "a\\b\\..\\c", "a\\b\\..\\..\\c", "..", "..\\", "..\\a", "..\\..\\a", ".", ".\\", ".\\a",
    "a.", "a..", "a...", "a.\\b", "a..\\b", "...", "...\\a", ".a", "..a", "a\\.b", "a\\..b", "a\\...\\b", "a/../b", "a/./b", "a\\\\b", "a\\\\..\\b", "a ", "a .", "a. ", "a*.", "a*", "a*..\\b", "VBB_ADVTrial\\VBB.exe",
};

static void lengths(const char *head, DWORD count, const char *tail) {
    WCH path[SIZE];
    DWORD n = 0, i;
    while (*head != 0) {
        path[n++] = (unsigned char)*head++;
    }
    for (i = 0; i < count; i++) {
        path[n++] = 'a';
    }
    while (*tail != 0) {
        path[n++] = (unsigned char)*tail++;
    }
    path[n] = 0;
    str("length=");
    number(n);
    fold(path, 1);
}

void entry(void) {
    static const char SYMBOLS[5] = {'a', '\\', '/', ':', '.'};
    WCH path[64];
    DWORD total = 1, size, n, k, i, j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    str("pathcanon: start\r\n");
    SetLastError(MARK);
    k = (DWORD)PathCanonicalizeW(result_text, NULL);
    str("null.path=");
    number(k);
    str(" error=");
    number(GetLastError());
    str("\r\n");
    path[0] = 'a';
    path[1] = 0;
    SetLastError(MARK);
    k = (DWORD)PathCanonicalizeW(NULL, path);
    str("null.result=");
    number(k);
    str(" error=");
    number(GetLastError());
    str("\r\n");
    for (size = 0; size <= 5; size++) {
        for (n = 0; n < total; n++) {
            DWORD rest = n;
            for (k = 0; k < size; k++) {
                path[k] = (unsigned char)SYMBOLS[rest % 5];
                rest /= 5;
            }
            path[size] = 0;
            fold(path, 0);
        }
        total *= 5;
    }
    for (i = 0; i < sizeof HEADS / sizeof HEADS[0]; i++) {
        for (j = 0; j < sizeof TAILS / sizeof TAILS[0]; j++) {
            n = 0;
            for (k = 0; HEADS[i][k] != 0; k++) {
                path[n++] = (unsigned char)HEADS[i][k];
            }
            for (k = 0; TAILS[j][k] != 0; k++) {
                path[n++] = (unsigned char)TAILS[j][k];
            }
            path[n] = 0;
            fold(path, 0);
        }
    }
    for (n = 250; n < 262; n++) {
        lengths("", n, "");
        lengths("C:\\", n, "");
        lengths("C:\\", n, "\\..\\b");
        lengths("C:\\b\\..\\", n, "");
        lengths("\\\\?\\C:\\", n, "");
    }
    lengths("C:\\", 600, "");
    str("pathcanon: exit\r\n");
    flush();
    ExitProcess(42);
}
