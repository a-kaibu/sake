/*
 * 名前つきのミューテックスの UTF-16 版の縦断シナリオ (kernel32 の CreateMutexW・OpenMutexW)。Unicode の体験版は
 * 二重起動を防ぐために CreateMutexW を呼び、GetLastError が ERROR_ALREADY_EXISTS かを見る。
 *
 * - first・again: 新しい名前と同じ名前で作った答えが NULL か、最後のエラー (前に 1234 にする)。
 * - ansi: 同じ名前を CreateMutexA で作った答えと最後のエラー (名前の空間は A と W で同じか)。
 * - open・open_missing: OpenMutexW(SYNCHRONIZE) の答えと最後のエラー。
 * - owned: 初めの持ち主を指定した新しい名前。null_name: 名前の無いミューテックス。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI CreateMutexW(LPVOID security, BOOL owner, const unsigned short *name);
IMPORT HANDLE WINAPI OpenMutexW(DWORD access, BOOL inherit, const unsigned short *name);
IMPORT HANDLE WINAPI CreateMutexA(LPVOID security, BOOL owner, LPCSTR name);

#define MARK 1234u

static const unsigned short NAME[] = {'S', 'a', 'k', 'e', 'M', 'u', 't', 'e', 'x', 'W', 0};
static const unsigned short OTHER[] = {'S', 'a', 'k', 'e', 'M', 'u', 't', 'e', 'x', 'O', 0};
static const unsigned short MISSING[] = {'S', 'a', 'k', 'e', 'N', 'o', 'n', 'e', 0};

static void row(const char *name, DWORD value, DWORD error) {
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    HANDLE handles[6];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mutexw: start\r\n");
    SetLastError(MARK);
    handles[0] = CreateMutexW(NULL, FALSE, NAME);
    row("first", handles[0] == NULL, GetLastError());
    SetLastError(MARK);
    handles[1] = CreateMutexW(NULL, FALSE, NAME);
    row("again", handles[1] == NULL, GetLastError());
    SetLastError(MARK);
    handles[2] = CreateMutexA(NULL, FALSE, "SakeMutexW");
    row("ansi", handles[2] == NULL, GetLastError());
    SetLastError(MARK);
    handles[3] = OpenMutexW(0x100000u, FALSE, NAME);
    row("open", handles[3] == NULL, GetLastError());
    SetLastError(MARK);
    row("open_missing", OpenMutexW(0x100000u, FALSE, MISSING) == NULL, GetLastError());
    SetLastError(MARK);
    handles[4] = CreateMutexW(NULL, TRUE, OTHER);
    row("owned", handles[4] == NULL, GetLastError());
    SetLastError(MARK);
    handles[5] = CreateMutexW(NULL, FALSE, NULL);
    row("null_name", handles[5] == NULL, GetLastError());
    put("mutexw: exit\r\n");
    ExitProcess(42);
}
