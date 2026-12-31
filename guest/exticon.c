/*
 * 資源の無い実行ファイル自身、アイコンの無い中身のファイル、ディレクトリからの ExtractIconA (shell32)。番号 0・1・-1 で、戻り値と
 * 最後のエラーを出力する。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI ExtractIconA(HANDLE instance, LPCSTR file, DWORD index);
IMPORT BOOL WINAPI DestroyIcon(HANDLE icon);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *into, DWORD size);
IMPORT HANDLE WINAPI CreateFileA(LPCSTR path, DWORD access, DWORD share, void *security, DWORD disposition, DWORD flags, HANDLE model);

IMPORT BOOL WINAPI CopyFileA(LPCSTR from, LPCSTR to, BOOL fail);

#define MARK 1234u

static void write_file(const char *path, const void *bytes, DWORD size) {
    DWORD written = 0;
    HANDLE file = CreateFileA(path, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, bytes, size, &written, NULL);
    CloseHandle(file);
}

static void ask(const char *name, const char *path) {
    static const DWORD indexes[] = {0, 1, 0xffffffffu};
    DWORD i;
    put(name);
    put("\r\n");
    for (i = 0; i < 3; i++) {
        SetLastError(MARK);
        HANDLE icon = ExtractIconA(NULL, path, indexes[i]);
        DWORD error = GetLastError();
        put(" index=");
        put_hex(indexes[i]);
        put(" error=");
        put_hex(error);
        if ((__UINTPTR_TYPE__)icon > 0xffff && indexes[i] != 0xffffffffu) {
            put(" icon\r\n");
            line(" destroy", (DWORD)DestroyIcon(icon));
        } else {
            line(" value", (DWORD)(__UINTPTR_TYPE__)icon);
        }
    }
}

void entry(void) {
    static char self[260];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("exticon: start\r\n");
    GetModuleFileNameA(NULL, self, sizeof self);
    ask("self", self);
    line("copied", (DWORD)CopyFileA(self, "copy.exe", 0));
    ask("copy", "copy.exe");
    write_file("plain.txt", "plain text\r\n", 12);
    ask("text", "plain.txt");
    write_file("empty.dat", "", 0);
    ask("empty", "empty.dat");
    write_file("mz.exe", "MZ", 2);
    ask("short exe", "mz.exe");
    ask("directory", ".");
    put("exticon: end\r\n");
    ExitProcess(42);
}
