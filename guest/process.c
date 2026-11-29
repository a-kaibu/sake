/*
 * プロセスの名前とコマンド行の縦断シナリオ (kernel32 の GetCommandLineA・GetModuleFileNameA):
 *
 * - GetCommandLineA はいつも同じ指し先を返し、コマンド行は実行ファイルの名前で終わる (引数が無い)。
 * - GetModuleFileNameA (NULL と実行ファイルの基底) は実行ファイルのパスを返し、成功では最後のエラーを
 *   0 にする。収まらないときは size - 1 文字と 0 を書き、size と ERROR_INSUFFICIENT_BUFFER を返す。
 *   知らない基底は 0 と ERROR_MOD_NOT_FOUND。
 *
 * パスとコマンド行の文字そのもの (実機では置いた所で変わる) は書かず、長さの関係と終わりの名前だけを書く。
 */
#include "out.h"

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);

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

    put("process: done\r\n");
    ExitProcess(42);
}
