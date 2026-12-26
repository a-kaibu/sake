/*
 * FormatMessageA と FormatMessageW のシステムのメッセージを問うゲスト。
 *
 * - FROM_SYSTEM と IGNORE_INSERTS (と ARGUMENT_ARRAY) で、ゲームが出す番号の文と長さ。文は A 版はバイト、W 版は
 *   UTF-16 の単位を 16 進で並べる (コードページに依らず比べられる)。
 * - 入れ物の大きさの境: 文の長さちょうど、長さ + 1、長さ - 1、8 (足りないときにどこまで書くか)。
 * - 言語の指定: 0、LANG_NEUTRAL/SUBLANG_DEFAULT (0x400)、英語 (米国) 0x409、日本語 0x411。
 * - ALLOCATE_BUFFER (入れ物を LocalAlloc で作る) の長さと、作った入れ物の文。
 * - 無い番号、FROM_SYSTEM でない旗。
 *
 * 各行の前に最後のエラーを 1234 にし、入れ物は 'Z' で埋めておく。同じ実行ファイルを Windows 実機と sake で動かし、
 * 標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT DWORD WINAPI FormatMessageA(DWORD flags, const void *source, DWORD id, DWORD language, char *buffer, DWORD size, void *arguments);
IMPORT DWORD WINAPI FormatMessageW(DWORD flags, const void *source, DWORD id, DWORD language, WCHAR *buffer, DWORD size, void *arguments);
IMPORT HANDLE WINAPI LocalFree(HANDLE memory);

#define MARK 1234u
#define SYSTEM 0x3200u
#define ALLOCATE 0x0100u

static char bytes[600];
static WCHAR units[600];

static void hex_byte(unsigned value) {
    char digits[3];
    unsigned high = (value >> 4) & 0xFu, low = value & 0xFu;
    digits[0] = (char)(high < 10 ? '0' + high : 'a' + (high - 10));
    digits[1] = (char)(low < 10 ? '0' + low : 'a' + (low - 10));
    digits[2] = 0;
    put(digits);
}

static void fill(void) {
    int i;
    for (i = 0; i < 600; i++) {
        bytes[i] = 'Z';
        units[i] = 'Z';
    }
}

/* 返った長さ n と、入れ物の先頭から n + 1 個 (終わりの 0 まで) を 16 進で出す。n が 0 なら渡した大きさの分
 * (途中まで書いたかを見る。0 なら先頭の一つ)。 */
static void show_a(const char *name, DWORD n, DWORD size) {
    DWORD error = GetLastError(), i, shown = n != 0 ? n + 1 : size == 0 ? 1 : size;
    put(name);
    put(" n=");
    put_hex(n);
    put(" error=");
    put_hex(error);
    put(" [");
    for (i = 0; i < shown && i < 600; i++) {
        hex_byte((unsigned char)bytes[i]);
    }
    put("]\r\n");
}

static void show_w(const char *name, DWORD n, DWORD size) {
    DWORD error = GetLastError(), i, shown = n != 0 ? n + 1 : size == 0 ? 1 : size;
    put(name);
    put(" n=");
    put_hex(n);
    put(" error=");
    put_hex(error);
    put(" [");
    for (i = 0; i < shown && i < 600; i++) {
        hex_byte(units[i] >> 8);
        hex_byte(units[i] & 0xFFu);
        put(" ");
    }
    put("]\r\n");
}

static DWORD message_a(const char *name, DWORD flags, DWORD id, DWORD language, DWORD size) {
    DWORD n;
    fill();
    SetLastError(MARK);
    n = FormatMessageA(flags, NULL, id, language, bytes, size, NULL);
    show_a(name, n, size);
    return n;
}

static DWORD message_w(const char *name, DWORD flags, DWORD id, DWORD language, DWORD size) {
    DWORD n;
    fill();
    SetLastError(MARK);
    n = FormatMessageW(flags, NULL, id, language, units, size, NULL);
    show_w(name, n, size);
    return n;
}

static void both(const char *name, DWORD id) {
    DWORD n;
    put("-- ");
    put(name);
    put("\r\n");
    n = message_a("a", SYSTEM, id, 0, 512);
    if (n != 0) {
        message_a("a.exact", SYSTEM, id, 0, n);
        message_a("a.plus1", SYSTEM, id, 0, n + 1);
        message_a("a.minus1", SYSTEM, id, 0, n - 1);
        message_a("a.small", SYSTEM, id, 0, 8);
    }
    n = message_w("w", SYSTEM, id, 0, 512);
    if (n != 0) {
        message_w("w.exact", SYSTEM, id, 0, n);
        message_w("w.plus1", SYSTEM, id, 0, n + 1);
        message_w("w.minus1", SYSTEM, id, 0, n - 1);
        message_w("w.small", SYSTEM, id, 0, 8);
    }
}

static void allocated(void) {
    char *text = NULL;
    WCHAR *wide = NULL;
    DWORD n, i;
    SetLastError(MARK);
    n = FormatMessageA(SYSTEM | ALLOCATE, NULL, 2, 0, (char *)&text, 0, NULL);
    put("alloc.a n=");
    put_hex(n);
    put(" error=");
    put_hex(GetLastError());
    put(" [");
    for (i = 0; text != NULL && i <= n; i++) {
        hex_byte((unsigned char)text[i]);
    }
    put("]\r\n");
    line("alloc.a.free", text != NULL && LocalFree(text) == NULL);
    SetLastError(MARK);
    n = FormatMessageW(SYSTEM | ALLOCATE, NULL, 2, 0, (WCHAR *)&wide, 0, NULL);
    put("alloc.w n=");
    put_hex(n);
    put(" error=");
    put_hex(GetLastError());
    put(" [");
    for (i = 0; wide != NULL && i <= n; i++) {
        hex_byte(wide[i] >> 8);
        hex_byte(wide[i] & 0xFFu);
        put(" ");
    }
    put("]\r\n");
    line("alloc.w.free", wide != NULL && LocalFree(wide) == NULL);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("formatmsg: start\r\n");

    both("success", 0);
    both("not_found", 2);
    both("path_not_found", 3);
    both("too_many_open", 4);
    both("denied", 5);
    both("handle", 6);
    both("memory", 8);
    both("sharing", 32);
    both("file_exists", 80);
    both("parameter", 0x57);
    both("disk_full", 112);
    both("insufficient_buffer", 0x7a);
    both("mod_not_found", 0x7e);
    both("proc_not_found", 0x7f);
    both("already_exists", 183);
    both("noaccess", 998);
    both("window_handle", 1400);

    put("-- hresult\r\n");
    both("hresult_file_not_found", 0x80070002u);
    both("hresult_denied", 0x80070005u);
    both("hresult_parameter", 0x80070057u);
    message_w("hresult_unknown.w", SYSTEM, 0x8007FFFFu, 0, 512);

    put("-- languages\r\n");
    message_a("lang.neutral_default.a", SYSTEM, 2, 0x400, 512);
    message_w("lang.neutral_default.w", SYSTEM, 2, 0x400, 512);
    message_a("lang.en_us.a", SYSTEM, 2, 0x409, 512);
    message_w("lang.en_us.w", SYSTEM, 2, 0x409, 512);
    message_a("lang.ja_jp.a", SYSTEM, 2, 0x411, 512);
    message_w("lang.ja_jp.w", SYSTEM, 2, 0x411, 512);

    put("-- others\r\n");
    message_a("plain_flags.a", 0x1200, 2, 0, 512);
    message_w("plain_flags.w", 0x1200, 2, 0, 512);
    message_a("unknown.a", SYSTEM, 0xFFFF, 0, 512);
    message_w("unknown.w", SYSTEM, 0xFFFF, 0, 512);
    message_a("zero_size.a", SYSTEM, 2, 0, 0);
    message_w("zero_size.w", SYSTEM, 2, 0, 0);
    message_a("max_width.a", SYSTEM | 0xFFu, 2, 0, 512);
    message_w("max_width.w", SYSTEM | 0xFFu, 2, 0, 512);
    allocated();

    put("formatmsg: end\r\n");
    ExitProcess(42);
}
