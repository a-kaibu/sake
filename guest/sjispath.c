/*
 * Shift_JIS (コードページ 932) の名前のファイルとディレクトリの縦断シナリオ (日本語版 Windows で測る):
 *
 * - GetACP が 932 であること (他のコードページなら、名前の読み方が違うので以下は意味を持たない)。
 * - 2 バイト目が 0x5C (`\`) の文字 (ソ 83 5C・表 95 5C・能 94 5C) を含む名前が、区切りで切れずに一つの
 *   名前になること: CreateDirectoryA・CreateFileA・GetFileAttributesA・DeleteFileA・RemoveDirectoryA と、
 *   GetFullPathNameA が返す長さと、名前の部分の始まり (`\` の後) の位置。
 * - 2 バイト目が 0x7C (`|`、ー 81 5B は違う) などの使えない文字に見えるバイトの名前 (ポ 83 7C)。
 * - 全角の英字の大文字と小文字 (ａ 82 81・Ａ 82 60) を同じ名前と見なすか。半角のカナ (ｱ B1) の名前。
 * - 先頭のバイトだけで終わる名前 (95)、変換できない組 (81 7F・95 20) の名前で、何が起きるか。変換できない組の
 *   名前が、MultiByteToWideChar の置き換え (U+30FB ・ 81 45) と同じ名前になるか。
 * - ギリシャ文字・キリル文字・ローマ数字の大文字と小文字 (α 83 BF・Α 83 9F、а 84 70・А 84 40、
 *   ⅰ FA 40・Ⅰ 87 54) を同じ名前と見なすか。
 * - GetFullPathNameA の入れ物が足りないときと、名前が区切りで終わるとき。
 *
 * 各行の前に最後のエラーを 0x1234 にし、関数の値と最後のエラーを書く。作ったものは最後に全て消す。
 */
#include "out.h"
#include "win.h"

IMPORT DWORD WINAPI GetACP(void);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT DWORD WINAPI GetFullPathNameA(LPCSTR name, DWORD size, char *buffer, char **file_part);

/* ソフト */
#define SOFT "\x83\x5c\x83\x74\x83\x67"
/* 表.txt */
#define TABLE "\x95\x5c.txt"
/* 能 */
#define NOU "\x94\x5c"
/* ポ.txt */
#define PO "\x83\x7c.txt"
/* ａ.txt と Ａ.txt */
#define SMALL_A "\x82\x81.txt"
#define LARGE_A "\x82\x60.txt"
/* ｱ.txt */
#define KANA "\xb1.txt"

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    line(" error", error);
}

static void make(const char *name, const char *path) {
    SetLastError(0x1234u);
    result(name, (DWORD)CreateDirectoryA(path, NULL));
}

static void unmake(const char *name, const char *path) {
    SetLastError(0x1234u);
    result(name, (DWORD)RemoveDirectoryA(path));
}

static void erase(const char *name, const char *path) {
    SetLastError(0x1234u);
    result(name, (DWORD)DeleteFileA(path));
}

static void attributes(const char *name, const char *path) {
    SetLastError(0x1234u);
    result(name, GetFileAttributesA(path));
}

/* `disposition` で開き、開けたら閉じる。 */
static void open_close(const char *name, const char *path, DWORD disposition) {
    HANDLE file;
    SetLastError(0x1234u);
    file = CreateFileA(path, GENERIC_READ | GENERIC_WRITE, 0, NULL, disposition, 0, NULL);
    result(name, (DWORD)(file != INVALID_HANDLE_VALUE));
    if (file != INVALID_HANDLE_VALUE) {
        CloseHandle(file);
    }
}

/* GetFullPathNameA (入れ物は `size` バイト) の長さと名前の部分の位置を、現在のディレクトリの長さ (`base`)
 * からの差で書く。 */
static void full_sized(const char *name, const char *path, DWORD base, DWORD size) {
    char buffer[520];
    char *part = NULL;
    DWORD got;
    DWORD i;
    SetLastError(0x1234u);
    got = GetFullPathNameA(path, size, buffer, &part);
    result(name, got - base);
    line("  part", part == NULL ? 0xFFFFFFFFu : (DWORD)(part - buffer) - base);
    put("  tail=");
    /* 入れ物が足りないときの中身は、現在のディレクトリの長さで見える所が変わるので書き出さない。 */
    for (i = base; got < size && i < got; i++) {
        DWORD byte = (unsigned char)buffer[i];
        char digits[3];
        digits[0] = "0123456789abcdef"[byte >> 4];
        digits[1] = "0123456789abcdef"[byte & 0xFu];
        digits[2] = 0;
        put(digits);
    }
    put("\r\n");
}

static void full(const char *name, const char *path, DWORD base) {
    full_sized(name, path, base, 520);
}

/* `small` の名前で作り、`large` の名前で開けるか (大文字と小文字を同じと見なすか) を書いて消す。 */
static void cased(const char *name, const char *small, const char *large) {
    put(name);
    put("\r\n");
    open_close("  create.small", small, CREATE_NEW);
    open_close("  open.large", large, OPEN_EXISTING);
    erase("  delete.small", small);
}

void entry(void) {
    char here[520];
    char *part = NULL;
    DWORD base;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sjispath: start\r\n");
    line("acp", GetACP());
    /* "x" の完全な名前から、現在のディレクトリ (区切りを含む) の長さを知る。 */
    base = GetFullPathNameA("x", sizeof(here), here, &part) - 1;

    make("mkdir.soft", SOFT);
    attributes("attr.soft", SOFT);
    attributes("attr.soft_lead", "\x83");
    open_close("create.soft_table", SOFT "\\" TABLE, CREATE_NEW);
    open_close("open.soft_table", SOFT "\\" TABLE, OPEN_EXISTING);
    attributes("attr.soft_table", SOFT "\\" TABLE);
    attributes("attr.soft_table_lead", SOFT "\\\x95");
    full("full.soft_table", SOFT "\\" TABLE, base);
    full("full.table", TABLE, base);
    full("full.nou_dir", NOU "\\a.txt", base);
    full("full.dotdot", SOFT "\\..\\" TABLE, base);

    make("mkdir.nou", NOU);
    attributes("attr.nou", NOU);
    open_close("create.nou_file", NOU "\\" TABLE, CREATE_NEW);
    erase("delete.nou_file", NOU "\\" TABLE);
    unmake("rmdir.nou", NOU);

    open_close("create.po", PO, CREATE_NEW);
    attributes("attr.po", PO);
    erase("delete.po", PO);

    open_close("create.small_a", SMALL_A, CREATE_NEW);
    open_close("open.large_a", LARGE_A, OPEN_EXISTING);
    erase("delete.large_a", LARGE_A);
    attributes("attr.small_a", SMALL_A);

    open_close("create.kana", KANA, CREATE_NEW);
    attributes("attr.kana", KANA);
    erase("delete.kana", KANA);

    open_close("create.lone_lead", "\x95", CREATE_NEW);
    attributes("attr.lone_lead", "\x95");
    erase("delete.lone_lead", "\x95");
    open_close("create.bad_pair", "\x81\x7f.txt", CREATE_NEW);
    attributes("attr.bad_pair", "\x81\x7f.txt");
    attributes("attr.bad_pair_other", "\x81\x80.txt");
    attributes("attr.bad_pair_replaced", "\x81\x45.txt");
    erase("delete.bad_pair", "\x81\x7f.txt");
    open_close("create.low_trail", "\x95\x20x.txt", CREATE_NEW);
    attributes("attr.low_trail_replaced", "\x81\x45x.txt");
    attributes("attr.low_trail_kept", "\x81\x45 x.txt");
    erase("delete.low_trail", "\x95\x20x.txt");

    cased("case.greek", "\x83\xbf.txt", "\x83\x9f.txt");
    cased("case.cyrillic", "\x84\x70.txt", "\x84\x40.txt");
    cased("case.roman", "\xfa\x40.txt", "\x87\x54.txt");

    full_sized("full.short", SOFT "\\" TABLE, base, 4);
    full("full.trailing", SOFT "\\", base);

    erase("delete.soft_table", SOFT "\\" TABLE);
    unmake("rmdir.soft", SOFT);
    attributes("attr.soft.gone", SOFT);
    put("sjispath: end\r\n");
    ExitProcess(42);
}
