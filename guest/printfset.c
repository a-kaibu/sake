/*
 * user32 の書式 (wsprintfA・wsprintfW) の、文字種を変えて書く文字と文字列の縦断シナリオ (ANSI のコードページで変わる)。
 *
 * - unit.*: ASCII でない文字 (U+3042、U+00E9、932 の先行バイト 0x82、二バイトの 0x82A0) の %c。
 * - text.*: UTF-16 の "あA" と 932 の "あA" (82 A0 41) を、それぞれの文字種で読む %ls と %hs の幅と精度。
 * - edge.*: 文字種を変えて書く所の 1024 文字の境目と、その後ろの書式が続くか。
 * - rest.*: 大きさ I32 の文字、-1 になる精度と印の組。
 * - tail: ページの終わりで切れる、終わりの 0 の無い文字列を精度つきで読む。
 */
#include "printed.h"

/* EXCEPTION_POINTERS の始めの語は EXCEPTION_RECORD の番地で、その始めの語は例外の番号。 */
typedef LONG(WINAPI *Filter)(const DWORD *const *pointers);
IMPORT Filter WINAPI SetUnhandledExceptionFilter(Filter filter);

static LONG WINAPI fault(const DWORD *const *pointers) {
    put("tail fault=");
    put_hex(pointers[0][0]);
    put("\r\n");
    ExitProcess(43);
}

void entry(void) {
    static const char *const units[] = {"%c", "%hc", "%lc", "%tc", "%C", "%tC", "%5lc|", "%-5lc|", "%5C|", "%-5hc|"};
    static const char *const wides[] = {"%ls", "%.0ls", "%.1ls", "%.2ls", "%.3ls", "%6ls|", "%-6ls|", "%06.1ls|", "%6.2ls|"};
    static const char *const narrows[] = {"%hs", "%.0hs", "%.1hs", "%.2hs", "%.3hs", "%6hs|", "%-6hs|", "%06.1hs|", "%6.2hs|"};
    static const char *const rest[] = {"%I32c|%x", "%I32C|%x", "%Ihd", "%08.4294967295d", "%08.4294967295x", "%.4294967295p", "%12.4294967295p", "%.4294967295c", "%.2147483648c", "%5.2147483648c", "%2147483649c", "%.2147483650d", "%2147483650d"};
    static const char *const strings[] = {"%I32s|%x", "%I32S|%x"};
    unsigned char *fixed;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    fixed = (unsigned char *)VirtualAlloc((void *)0x20000000, 4096, 0x3000, 4);
    line("fixed", (DWORD)fixed);
    if (fixed != (unsigned char *)0x20000000) {
        ExitProcess(1);
    }
    fixed[0] = 0x42;
    fixed[1] = 0x30;
    fixed[2] = 'A';
    fixed[0x100] = 0x82;
    fixed[0x101] = 0xA0;
    fixed[0x102] = 'A';
    fixed[0x200] = 'A';
    fixed[0x202] = 'B';
    fixed[0xFFD] = 'X';
    fixed[0xFFE] = 'Y';
    fixed[0xFFF] = 'Z';
    leads();
    row("unit.3042", ALL(units), 0x3042, 7, 8);
    row("unit.e9", ALL(units), 0xE9, 7, 8);
    row("unit.82", ALL(units), 0x82, 7, 8);
    row("unit.82a0", ALL(units), 0x82A0, 7, 8);
    row("unit.a082", ALL(units), 0xA082, 7, 8);
    row("text.wide", ALL(wides), 0x20000000u, 7, 8);
    row("text.narrow", ALL(narrows), 0x20000100u, 7, 8);
    row("rest", ALL(rest), 0x5A, 7, 8);
    row("rest", ALL(strings), 0x20000200u, 7, 8);
    edge("%s%ls|z", 0x20000200u, 0);
    edge("%s%hs|z", 0x20000200u, 0);
    edge("%s%.0ls|z", 0x20000200u, 0);
    edge("%s%.0hs|z", 0x20000200u, 0);
    edge("%s%lc|z", 'Z', 0);
    edge("%s%hc|z", 'Z', 0);
    edge("%s%4lc|z", 'Z', 0);
    edge("%s%-4hc|z", 'Z', 0);
    edge("%s%ls|z", 0x20000000u, 0);
    edge("%s%d|z", 5, 0);
    SetUnhandledExceptionFilter(fault);
    one("tail", "%.3hs", 0x20000FFDu, 0, 0);
    put("printfset: end\r\n");
    ExitProcess(42);
}
