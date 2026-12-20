/*
 * 環境変数の展開 (kernel32 の ExpandEnvironmentStringsA)。体験版 206195984562 の WinRAR の自己解凍書庫は、題
 * "いたずら～僕だけの絶対領域～体験版2" (Shift_JIS、% を含まない) を大きさ 0x1000 の場所へ展開する。
 * それぞれの元の文字列について、答え・最後のエラー (呼ぶ前に 1234)・書いたバイト (書かれなかった所は '#' のまま、
 * 0 まで 16 進で) を書く:
 * - % を含まない ASCII と Shift_JIS (十分な大きさ、ちょうどの大きさ、一つ足りない、0 と NULL)
 * - 書いた変数 (SAKEGUEST_ で始まる) の %名前%、名前の大文字と小文字、無い変数、閉じない %、%% と空の名前
 * - 値が Shift_JIS の変数
 * 実機の環境には他の変数があるので、SAKEGUEST_ で始まる変数だけを使う。
 */
#include "out.h"

IMPORT DWORD WINAPI ExpandEnvironmentStringsA(LPCSTR source, char *dest, DWORD size);

#define MARK 1234u

static char buffer[96];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void expand(const char *name, const char *source, DWORD size, int null_dest) {
    DWORD answer;
    DWORD error;
    DWORD i;
    for (i = 0; i < sizeof buffer; i++) {
        buffer[i] = '#';
    }
    SetLastError(MARK);
    answer = ExpandEnvironmentStringsA(source, null_dest ? NULL : buffer, size);
    error = GetLastError();
    put(name);
    put_value(" answer", answer);
    put_value(" error", error);
    put(" bytes");
    for (i = 0; i < sizeof buffer && buffer[i] != '#'; i++) {
        put(" ");
        put_hex((DWORD)(unsigned char)buffer[i]);
        if (buffer[i] == 0) {
            break;
        }
    }
    put("\r\n");
}

void entry(void) {
    /* "いたずら～僕だけの絶対領域～体験版2" (Shift_JIS 35 バイト、17 文字)。 */
    static const char title[] = "\x82\xa2\x82\xbd\x82\xb8\x82\xe7\x81\x60\x96\x6c\x82\xbe\x82\xaf\x82\xcc\x90\xe2\x91\xce\x97\xcc"
                                "\x88\xe6\x81\x60\x91\xcc\x8c\xb1\x94\xc5\x32";
    /* "体験版" (Shift_JIS 6 バイト)。 */
    static const char word[] = "\x91\xcc\x8c\xb1\x94\xc5";
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("expandenv: start\r\n");
    expand("ascii", "abc", sizeof buffer, 0);
    expand("ascii.exact", "abc", 4, 0);
    expand("ascii.short", "abc", 3, 0);
    expand("ascii.zero", "abc", 0, 1);
    expand("title", title, 0x1000 > sizeof buffer ? sizeof buffer : 0x1000, 0);
    expand("title.exact", title, 36, 0);
    expand("title.chars", title, 18, 0);
    expand("title.short", title, 35, 0);
    expand("title.zero", title, 0, 1);
    SetEnvironmentVariableA("SAKEGUEST_VALUE", "xyz");
    SetEnvironmentVariableA("SAKEGUEST_WORD", word);
    expand("var", "a%SAKEGUEST_VALUE%b", sizeof buffer, 0);
    expand("var.lower", "%sakeguest_value%", sizeof buffer, 0);
    expand("var.missing", "a%SAKEGUEST_NONE%b", sizeof buffer, 0);
    expand("var.open", "a%SAKEGUEST_VALUE", sizeof buffer, 0);
    expand("var.empty", "a%%b", sizeof buffer, 0);
    expand("var.word", "<%SAKEGUEST_WORD%>", sizeof buffer, 0);
    expand("var.word.exact", "<%SAKEGUEST_WORD%>", 9, 0);
    expand("var.short", "a%SAKEGUEST_VALUE%b", 5, 0);
    put("expandenv: end\r\n");
    ExitProcess(42);
}
