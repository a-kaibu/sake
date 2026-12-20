/*
 * プロセスの名前とコマンド行の縦断シナリオ (kernel32 の GetCommandLineA・GetCommandLineW・GetModuleFileNameA・
 * GetModuleFileNameW):
 *
 * - GetCommandLineA はいつも同じ指し先を返し、コマンド行は実行ファイルの名前で終わる (引数が無い)。
 * - GetCommandLineW もいつも同じ指し先 (A 版とは別の所) を返し、各語は A 版の各バイトと同じ (ASCII のパス)。
 * - GetModuleFileNameA (NULL と実行ファイルの基底) は実行ファイルのパスを返し、成功では最後のエラーを
 *   0 にする。収まらないときは size - 1 文字と 0 を書き、size と ERROR_INSUFFICIENT_BUFFER を返す。
 *   知らない基底は 0 と ERROR_MOD_NOT_FOUND。
 *
 * - GetModuleFileNameW (実行ファイルと kernel32) は A 版と同じ長さと各語 (ASCII のパス) を、同じ切り詰めと最後の
 *   エラーで書く。
 *
 * - SetHandleCount は渡した数を返す (Win32 ではハンドルの数に上限が無い)。
 *
 * パスとコマンド行の文字そのもの (実機では置いた所で変わる) は書かず、長さの関係と終わりの名前だけを書く。
 */
#include "out.h"

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT DWORD WINAPI SetHandleCount(DWORD count);
IMPORT const unsigned short *WINAPI GetCommandLineW(void);
IMPORT DWORD WINAPI GetModuleFileNameW(HANDLE module, unsigned short *name, DWORD size);


static int ends_with_name(const char *text, DWORD len, const char *name) {
    DWORD n = length(name);
    DWORD i;
    if (len < n) {
        return 0;
    }
    for (i = 0; i < n; i++) {
        char a = text[len - n + i];
        char b = name[i];
        if (a >= 'A' && a <= 'Z') {
            a = (char)(a + ('a' - 'A'));
        }
        if (a != b) {
            return 0;
        }
    }
    return 1;
}

static char full[600];
static char part[600];

static unsigned short wpath[600];

static void fill_wide(void) {
    DWORD i;
    for (i = 0; i < 600; i++) {
        wpath[i] = 0x2323u;
    }
}

/* wpath の先頭 n 語が A 版のパス (full) の各バイトと同じか。 */
static DWORD wide_matches(DWORD n) {
    DWORD i;
    for (i = 0; i < n; i++) {
        if (wpath[i] != (unsigned char)full[i]) {
            return 0;
        }
    }
    return 1;
}

/* GetModuleFileNameW を A 版 (full に長さ len で読んだパス) と比べる。module は A 版と同じモジュール。 */
static void module_wide(const char *name, HANDLE module, DWORD len) {
    DWORD got;
    put(name);
    put("\r\n");
    fill_wide();
    SetLastError(0x1234u);
    got = GetModuleFileNameW(module, wpath, 600);
    line("modulew.length_matches_a", (DWORD)(got == len));
    line("modulew.units_match_a", wide_matches(len + 1));
    line("modulew.error", GetLastError());
    fill_wide();
    SetLastError(0x1234u);
    got = GetModuleFileNameW(module, wpath, len + 1);
    line("modulew.fit.length", (DWORD)(got == len));
    line("modulew.fit.terminated", (DWORD)(wpath[len] == 0 && wide_matches(len)));
    line("modulew.fit.error", GetLastError());
    fill_wide();
    SetLastError(0);
    got = GetModuleFileNameW(module, wpath, len);
    line("modulew.short.returns_size", (DWORD)(got == len));
    line("modulew.short.terminated", (DWORD)(wpath[len - 1] == 0 && wide_matches(len - 1)));
    line("modulew.short.after", wpath[len]);
    line("modulew.short.error", GetLastError());
    fill_wide();
    SetLastError(0);
    line("modulew.one.returns", GetModuleFileNameW(module, wpath, 1));
    line("modulew.one.first", wpath[0]);
    line("modulew.one.second", wpath[1]);
    line("modulew.one.error", GetLastError());
    fill_wide();
    SetLastError(0);
    line("modulew.zero.returns", GetModuleFileNameW(module, wpath, 0));
    line("modulew.zero.first", wpath[0]);
    line("modulew.zero.error", GetLastError());
}

static void fill(char value) {
    DWORD i;
    for (i = 0; i < sizeof(part); i++) {
        part[i] = value;
    }
}

static int same_prefix(DWORD n) {
    DWORD i;
    for (i = 0; i < n; i++) {
        if (part[i] != full[i]) {
            return 0;
        }
    }
    return 1;
}

void entry(void) {
    LPCSTR command;
    const unsigned short *wide;
    DWORD len, got, end;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("process: start\r\n");

    command = GetCommandLineA();
    line("command.same", (DWORD)(command == GetCommandLineA()));
    end = length(command);
    while (end > 0 && (command[end - 1] == ' ' || command[end - 1] == '"')) {
        end--;
    }
    line("command.ends_with_exe", (DWORD)ends_with_name(command, end, "process.exe"));
    wide = GetCommandLineW();
    line("commandw.same", (DWORD)(wide == GetCommandLineW()));
    line("commandw.apart_from_a", (DWORD)((const void *)wide != (const void *)command));
    len = length(command);
    got = 1;
    for (end = 0; end <= len; end++) {
        if (wide[end] != (unsigned short)(unsigned char)command[end]) {
            got = 0;
        }
    }
    line("commandw.matches_a", got);

    SetLastError(0x1234u);
    len = GetModuleFileNameA(NULL, full, sizeof(full));
    line("module.error", GetLastError());
    line("module.length_matches", (DWORD)(len == length(full)));
    line("module.ends_with_exe", (DWORD)ends_with_name(full, len, "\\process.exe"));
    line("module.drive", (DWORD)(len > 3 && full[1] == ':' && full[2] == '\\'));
    fill('#');
    line("module.base.same", (DWORD)(GetModuleFileNameA(GetModuleHandleA(NULL), part, sizeof(part)) == len && same_prefix(len + 1)));

    fill('#');
    SetLastError(0x1234u);
    got = GetModuleFileNameA(NULL, part, len + 1);
    line("fit.length", (DWORD)(got == len));
    line("fit.terminated", (DWORD)(part[len] == 0 && same_prefix(len)));
    line("fit.error", GetLastError());

    fill('#');
    SetLastError(0);
    got = GetModuleFileNameA(NULL, part, len);
    line("short.returns_size", (DWORD)(got == len));
    line("short.terminated", (DWORD)(part[len - 1] == 0 && same_prefix(len - 1)));
    line("short.after", (DWORD)(unsigned char)part[len]);
    line("short.error", GetLastError());

    fill('#');
    SetLastError(0);
    line("one.returns", GetModuleFileNameA(NULL, part, 1));
    line("one.first", (DWORD)(unsigned char)part[0]);
    line("one.second", (DWORD)(unsigned char)part[1]);
    line("one.error", GetLastError());

    fill('#');
    SetLastError(0);
    line("zero.returns", GetModuleFileNameA(NULL, part, 0));
    line("zero.first", (DWORD)(unsigned char)part[0]);
    line("zero.error", GetLastError());

    SetLastError(0);
    line("unknown.returns", GetModuleFileNameA((HANDLE)0x12340000u, part, sizeof(part)));
    line("unknown.error", GetLastError());

    len = GetModuleFileNameA(NULL, full, sizeof(full));
    module_wide("modulew: exe", NULL, len);
    len = GetModuleFileNameA(GetModuleHandleA("kernel32.dll"), full, sizeof(full));
    module_wide("modulew: kernel32", GetModuleHandleA("kernel32.dll"), len);
    SetLastError(0);
    line("modulew.unknown.returns", GetModuleFileNameW((HANDLE)0x12340000u, wpath, 600));
    line("modulew.unknown.error", GetLastError());

    {
        static const DWORD counts[5] = {0, 1, 20, 255, 0xFFFFFFFFu};
        static const char *const names[5] = {"handles.0", "handles.1", "handles.20", "handles.255", "handles.max"};
        DWORD i;
        for (i = 0; i < 5; i++) {
            SetLastError(0x1234u);
            put(names[i]);
            put("=");
            put_hex(SetHandleCount(counts[i]));
            put(" error=");
            put_hex(GetLastError());
            put("\r\n");
        }
    }

    put("process: done\r\n");
    ExitProcess(42);
}
