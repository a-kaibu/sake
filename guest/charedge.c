/*
 * 文字を進む関数の端の縦断シナリオ (user32 の CharNextExA・CharPrevExA・CharPrevW)。
 *
 * - next.*・prev.*: 使えるコードページ (1252・932) と使えないコードページ (9999) で、終わりの 0 と、今が初め以前のとき、
 *   一つ後ろのときに動く数と最後のエラー。引数の WORD の上の語も渡す。
 * - wide.odd.*: 初めからの間が奇数のバイトのときに CharPrevW が返す位置 (初めからのバイトの数)。
 */
#include "out.h"

IMPORT char *WINAPI CharNextExA(DWORD page, const char *current, DWORD flags);
IMPORT char *WINAPI CharPrevExA(DWORD page, const char *start, const char *current, DWORD flags);
IMPORT char *WINAPI CharPrevW(const char *start, const char *current);

#define MARK 1234u

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void page(const char *name, DWORD number) {
    static const char text[] = "a\x81\x40";
    const char *middle = text + 1;
    put(name);
    put("\r\n");
    SetLastError(MARK);
    result(" next.end", (DWORD)(CharNextExA(number, text + 3, 0) - text));
    SetLastError(MARK);
    result(" next.lead", (DWORD)(CharNextExA(number, middle, 0) - text));
    SetLastError(MARK);
    result(" prev.same", (DWORD)(CharPrevExA(number, middle, middle, 0) - text));
    SetLastError(MARK);
    result(" prev.before", (DWORD)(CharPrevExA(number, middle, text, 0) - text));
    SetLastError(MARK);
    result(" prev.one", (DWORD)(CharPrevExA(number, text, middle, 0) - text));
    SetLastError(MARK);
    result(" prev.end", (DWORD)(CharPrevExA(number, text, text + 3, 0) - text));
}

void entry(void) {
    static const char wide[] = "a\0\x01\x03\x01\x03" "b\0c\0\0";
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page("western", 1252u);
    page("japanese", 932u);
    page("japanese.high", 0x123403A4u);
    page("missing", 9999u);
    for (i = 1; i < 10u; i += 2) {
        SetLastError(MARK);
        result("wide.odd", (DWORD)(CharPrevW(wide, wide + i) - wide));
    }
    ExitProcess(42);
}
