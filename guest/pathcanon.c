/*
 * パスの `.` と `..` を畳む縦断シナリオ (shlwapi の PathCanonicalizeW)。Unity 5.6 は自分の実行ファイルの名前を渡す。
 *
 * 5 つの字 (`a` `\` `/` `:` `.`) を長さ 0 から 4 まで並べた全ての文字列 (781 個。長さ 5 は `guest/pathcanon5.c`) と、選んだ文字列 (頭が `C:\`・`\\s\s`・
 * `\\?\` のものなど) について、一つごとに一行 `<文字列> -> <答え> <結果>` を書く。最後のエラーは呼ぶ前に 1234 にし、変われば
 * ` !<値>` を足す。結果の入れ物は 'x' で埋めてから渡す。長い名前は `#<数>` (`a` をその数だけ) で作り、結果の長さだけを書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "pathfold.h"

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
    WCH path[64];
    DWORD size, n, k, i, j;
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
    for (size = 0; size <= 4; size++) {
        strings(size);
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
