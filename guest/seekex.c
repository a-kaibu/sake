/*
 * ファイルの位置を 64 ビットで動かす SetFilePointerEx の縦断シナリオ (体験版 2199 は .pk の書庫の中を動く)。
 *
 * 各呼び出しの前に最後のエラーを 1234、受け取る 64 ビットを 0xEEEEEEEE_EEEEEEEE にし、答え・最後のエラー・受け取った値と、
 * 後の位置 (SetFilePointer(0, NULL, FILE_CURRENT)) を書く: 始め・今・終わりから、長さの先、0 より前、2^32 を越える位置、
 * 符号つきの 64 ビットに収まらない位置、NULL の受け取り先、知らない始まり、閉じたハンドル、標準出力でないイベント。
 */
#include "out.h"

IMPORT BOOL WINAPI SetFilePointerEx(HANDLE file, LONGLONG distance, LONGLONG *moved, DWORD method);

#define MARK 1234u

static HANDLE file;

static void at(void) {
    LONG high = 0;
    DWORD low = SetFilePointer(file, 0, &high, 1);
    put(" at=");
    put_hex((DWORD)high);
    put(":");
    put_hex(low);
    put("\r\n");
}

static void seek(const char *name, HANDLE handle, LONGLONG distance, int with_out, DWORD method) {
    unsigned long long moved = 0xEEEEEEEEEEEEEEEEull;
    BOOL ok;
    DWORD error;
    SetLastError(MARK);
    ok = SetFilePointerEx(handle, distance, with_out ? (LONGLONG *)&moved : NULL, method);
    error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)ok);
    put(" error=");
    put_hex(error);
    put(" moved=");
    put_hex((DWORD)(moved >> 32));
    put(":");
    put_hex((DWORD)moved);
    at();
}

void entry(void) {
    DWORD written = 0;
    HANDLE closed;
    HANDLE event;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("seekex: start\r\n");
    file = CreateFileA("seekex.tmp", GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
    line("open", file != INVALID_HANDLE_VALUE);
    line("write", (DWORD)WriteFile(file, "0123456789", 10, &written, NULL));
    seek("begin", file, 4, 1, 0);
    seek("current", file, 3, 1, 1);
    seek("current.back", file, -5, 1, 1);
    seek("end", file, -1, 1, 2);
    seek("end.over", file, 7, 1, 2);
    seek("negative", file, -1, 1, 0);
    seek("negative.current", file, -18, 1, 1);
    seek("large", file, 0x123456789LL, 1, 0);
    seek("large.current", file, 1, 1, 1);
    seek("low.ones", file, 0xFFFFFFFFLL, 1, 0);
    seek("most", file, 0x7FFFFFFFFFFFFFFFLL, 1, 0);
    seek("most.over", file, 1, 1, 1);
    seek("least", file, (LONGLONG)0x8000000000000000ull, 1, 0);
    seek("null", file, 2, 0, 0);
    seek("null.negative", file, -3, 0, 1);
    seek("method", file, 1, 1, 3);
    seek("method.negative", file, -9, 1, 4);
    closed = CreateFileA("seekex.tmp", GENERIC_READ, 3, NULL, OPEN_EXISTING, 0x80u, NULL);
    line("shared", closed != INVALID_HANDLE_VALUE);
    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    seek("event", event, 1, 1, 0);
    CloseHandle(event);
    seek("closed", event, 1, 1, 0);
    line("close", (DWORD)CloseHandle(file));
    line("delete", (DWORD)DeleteFileA("seekex.tmp"));
    put("seekex: end\r\n");
    ExitProcess(42);
}
