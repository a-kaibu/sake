/*
 * 標準のハンドルを写す縦断シナリオ (kernel32 の DuplicateHandle)。Unity (体験版 35b2) の C の実行時は、標準出力と標準エラーを継承つきで
 * 写してから元を閉じ、同じ番号の空きへ記録のファイルを開く。
 *
 * - copy の行は、答え・最後のエラー・写しが新しい値か・継承の印・元と同じ種類 (GetFileType) か。
 * - 写した標準出力へ書けることと、写しを閉じても元へ書けること、元を閉じても写しへ書けることを確かめる。
 *   (閉じた番号が次に開くものに使われるかは、実機でも走らせるたびに変わる。)
 */
#include "out.h"

IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT BOOL WINAPI DuplicateHandle(HANDLE from_process, HANDLE source, HANDLE to_process, HANDLE *target, DWORD access, BOOL inherit, DWORD options);
IMPORT BOOL WINAPI GetHandleInformation(HANDLE handle, DWORD *flags);

#define MARK 1234u
#define STD_INPUT 0xFFFFFFF6u
#define STD_ERROR 0xFFFFFFF4u

static HANDLE copy(const char *name, HANDLE source, BOOL inherit) {
    HANDLE target = NULL;
    DWORD error, flags = 99;
    BOOL result;
    SetLastError(MARK);
    result = DuplicateHandle(GetCurrentProcess(), source, GetCurrentProcess(), &target, 0, inherit, 2);
    error = GetLastError();
    GetHandleInformation(target, &flags);
    put("copy.");
    put(name);
    put(" result=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
    put(" new=");
    put_hex(target != source && target != NULL);
    put(" flags=");
    put_hex(flags);
    put(" same_type=");
    put_hex(GetFileType(target) == GetFileType(source));
    put("\r\n");
    return target;
}

static void shut(const char *name, HANDLE handle) {
    BOOL result;
    SetLastError(MARK);
    result = CloseHandle(handle);
    put("close.");
    put(name);
    put(" result=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    HANDLE original, written, plain, error, input;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    original = out;
    input = copy("input", GetStdHandle(STD_INPUT), TRUE);
    written = copy("output", original, TRUE);
    plain = copy("output.kept", original, FALSE);
    error = copy("error", GetStdHandle(STD_ERROR), TRUE);
    shut("input", input);
    shut("error", error);
    out = plain;
    put("written to the plain copy\r\n");
    out = original;
    shut("plain", plain);
    out = written;
    shut("original", original);
    line("std_unchanged", GetStdHandle(STD_OUTPUT_HANDLE) == original);
    put("dupstd: end\r\n");
    ExitProcess(42);
}
