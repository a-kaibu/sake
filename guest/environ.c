/*
 * 環境変数の縦断シナリオ (kernel32 の GetEnvironmentVariableA・SetEnvironmentVariableA・
 * GetEnvironmentStringsA・GetEnvironmentStrings・FreeEnvironmentStringsA):
 *
 * - 書いた値を読める。名前は大文字と小文字を区別せず、書き直しても最初の綴りが残る。
 * - 読む: 収まれば長さ、収まらなければ 0 を含めた要る大きさ (何も書かない)。無ければ 0 と
 *   ERROR_ENVVAR_NOT_FOUND。空の値は 0。
 * - 書く: 値の NULL は消す。空の名前と = を含む名前は ERROR_INVALID_PARAMETER。
 * - GetEnvironmentStringsA の写しは「名前=値」を 0 で区切り、もう一つの 0 で終わる。
 * - GetEnvironmentStrings (接尾辞の無い名前) も同じ中身の別の写しを返し、FreeEnvironmentStringsA で返せる。
 *
 * 実機の環境には他の変数 (CI の SAKE_LLVM_BIN など) があるので、SAKEGUEST_ で始まる変数だけを書く。
 */
#include "out.h"

static char buffer[64];

static void fill(void) {
    DWORD i;
    for (i = 0; i < sizeof(buffer); i++) {
        buffer[i] = '#';
    }
}

static int same(const char *a, const char *b) {
    while (*a != 0 && *a == *b) {
        a++;
        b++;
    }
    return *a == *b;
}

static int starts(const char *text, const char *prefix) {
    while (*prefix != 0) {
        if (*text++ != *prefix++) {
            return 0;
        }
    }
    return 1;
}

/* 写しの中の SAKEGUEST_ で始まる項目を、出てきた順に数え、最初の項目の綴りと値を確かめる。 */
static void block_lines(void) {
    char *block = GetEnvironmentStringsA();
    char *p = block;
    DWORD sake = 0, order = 0, first_spelling = 0;
    while (*p != 0) {
        if (starts(p, "SAKEGUEST_")) {
            sake++;
            order = order * 31u + (DWORD)p[10];
            if (starts(p, "SAKEGUEST_Mixed=")) {
                first_spelling = same(p, "SAKEGUEST_Mixed=second");
            }
        }
        p += length(p) + 1;
    }
    line("block.sake_count", sake);
    line("block.order", order);
    line("block.spelling", first_spelling);
    line("block.free", (DWORD)FreeEnvironmentStringsA(block));
}

/* 写しの全体の長さ (最後の 0 を含む)。 */
static DWORD block_length(const char *block) {
    const char *p = block;
    while (*p != 0) {
        p += length(p) + 1;
    }
    return (DWORD)(p - block) + 1;
}

/* GetEnvironmentStrings と GetEnvironmentStringsA の写しを比べる。 */
static void plain_lines(void) {
    char *plain = GetEnvironmentStrings();
    char *ansi = GetEnvironmentStringsA();
    DWORD len = block_length(plain), i, same_bytes = len == block_length(ansi);
    for (i = 0; same_bytes && i < len; i++) {
        same_bytes = plain[i] == ansi[i];
    }
    line("plain.same", same_bytes);
    line("plain.distinct", plain != ansi);
    line("plain.free", (DWORD)FreeEnvironmentStringsA(plain));
    line("plain.free.ansi", (DWORD)FreeEnvironmentStringsA(ansi));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("environ: start\r\n");

    SetLastError(0x1234u);
    line("set.ok", (DWORD)SetEnvironmentVariableA("SAKEGUEST_Mixed", "first"));
    line("set.error", GetLastError());
    fill();
    SetLastError(0x1234u);
    line("get.length", GetEnvironmentVariableA("SAKEGUEST_MIXED", buffer, sizeof(buffer)));
    line("get.value", (DWORD)same(buffer, "first"));
    line("get.error", GetLastError());
    line("reset.ok", (DWORD)SetEnvironmentVariableA("sakeguest_mixed", "second"));
    fill();
    line("reset.length", GetEnvironmentVariableA("SakeGuest_Mixed", buffer, sizeof(buffer)));
    line("reset.value", (DWORD)same(buffer, "second"));

    fill();
    SetLastError(0x1234u);
    line("short.returns", GetEnvironmentVariableA("SAKEGUEST_MIXED", buffer, 6));
    line("short.untouched", (DWORD)(unsigned char)buffer[0]);
    line("short.error", GetLastError());
    line("exact.returns", GetEnvironmentVariableA("SAKEGUEST_MIXED", buffer, 7));
    line("query.returns", GetEnvironmentVariableA("SAKEGUEST_MIXED", NULL, 0));

    SetLastError(0);
    line("missing.returns", GetEnvironmentVariableA("SAKEGUEST_NOT_THERE", buffer, sizeof(buffer)));
    line("missing.error", GetLastError());

    line("empty.set", (DWORD)SetEnvironmentVariableA("SAKEGUEST_EMPTY", ""));
    fill();
    SetLastError(0x1234u);
    line("empty.returns", GetEnvironmentVariableA("SAKEGUEST_EMPTY", buffer, sizeof(buffer)));
    line("empty.first", (DWORD)(unsigned char)buffer[0]);
    line("empty.error", GetLastError());

    line("z.set", (DWORD)SetEnvironmentVariableA("SAKEGUEST_Z", "z"));
    line("a.set", (DWORD)SetEnvironmentVariableA("SAKEGUEST_A", "a"));
    block_lines();
    plain_lines();

    line("delete.ok", (DWORD)SetEnvironmentVariableA("SAKEGUEST_Z", NULL));
    SetLastError(0);
    line("delete.gone", GetEnvironmentVariableA("SAKEGUEST_Z", buffer, sizeof(buffer)));
    line("delete.gone.error", GetLastError());
    SetLastError(0);
    line("delete.missing", (DWORD)SetEnvironmentVariableA("SAKEGUEST_NOT_THERE", NULL));
    line("delete.missing.error", GetLastError());

    SetLastError(0);
    line("bad.empty_name", (DWORD)SetEnvironmentVariableA("", "x"));
    line("bad.empty_name.error", GetLastError());
    SetLastError(0);
    line("bad.equals", (DWORD)SetEnvironmentVariableA("SAKEGUEST_A=B", "x"));
    line("bad.equals.error", GetLastError());
    SetLastError(0);
    line("bad.equals.get", GetEnvironmentVariableA("SAKEGUEST_A=B", buffer, sizeof(buffer)));
    line("bad.equals.get.error", GetLastError());

    put("environ: done\r\n");
    ExitProcess(42);
}
