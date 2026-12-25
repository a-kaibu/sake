/*
 * 名前付きのパイプの一まとめの往復 (kernelbase.dll の一部): kernel32 の CallNamedPipeA と CallNamedPipeW。どちらも、開き、
 * メッセージの読み方にし、書いて返事を読み、閉じるだけで、互換層の関数を順に呼べば足りる。開けなければ、空きを一度待ってもう一度
 * 開き、それでも開けなければその最後のエラーで FALSE (待つ方のエラーは返さない)。測った決まりは guest/npcall.golden。
 */
typedef unsigned int DWORD;
typedef int BOOL;
typedef void *HANDLE;
typedef unsigned short WCHAR;

#define WINAPI __stdcall
/* 証明 (guest/crt/proofs/pipecall.c) は、互換層の口を自分で置く。 */
#ifdef SAKE_PROOF
#define IMPORT
#else
#define IMPORT __declspec(dllimport)
#endif
#define FALSE 0
#define GENERIC_READ 0x80000000u
#define GENERIC_WRITE 0x40000000u
#define OPEN_EXISTING 3u
#define PIPE_READMODE_MESSAGE 2u
#define INVALID_HANDLE_VALUE ((HANDLE)(__INTPTR_TYPE__)-1)

IMPORT HANDLE WINAPI CreateFileA(const char *name, DWORD access, DWORD share, void *security, DWORD how, DWORD flags, HANDLE model);
IMPORT HANDLE WINAPI CreateFileW(const WCHAR *name, DWORD access, DWORD share, void *security, DWORD how, DWORD flags, HANDLE model);
IMPORT BOOL WINAPI WaitNamedPipeA(const char *name, DWORD milliseconds);
IMPORT BOOL WINAPI WaitNamedPipeW(const WCHAR *name, DWORD milliseconds);
IMPORT BOOL WINAPI SetNamedPipeHandleState(HANDLE pipe, DWORD *mode, DWORD *collect, DWORD *timeout);
IMPORT BOOL WINAPI TransactNamedPipe(HANDLE pipe, void *in, DWORD in_size, void *out, DWORD out_size, DWORD *read, void *overlapped);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT void WINAPI CrtUnsupported(const char *api, const char *what);

/* 開いた端 pipe で往復して閉じる。最後のエラーは、失敗した呼び出しのもの。 */
static BOOL exchange(HANDLE pipe, void *in, DWORD in_size, void *out, DWORD out_size, DWORD *read) {
    DWORD mode = PIPE_READMODE_MESSAGE;
    BOOL ok = SetNamedPipeHandleState(pipe, &mode, 0, 0) && TransactNamedPipe(pipe, in, in_size, out, out_size, read, 0);
    CloseHandle(pipe);
    return ok;
}

BOOL WINAPI CallNamedPipeA(const char *name, void *in, DWORD in_size, void *out, DWORD out_size, DWORD *read, DWORD milliseconds) {
    HANDLE pipe;
    if (name == 0) {
        CrtUnsupported("CallNamedPipeA", "NULL の名前");
    }
    pipe = CreateFileA(name, GENERIC_READ | GENERIC_WRITE, 0, 0, OPEN_EXISTING, 0, 0);
    if (pipe == INVALID_HANDLE_VALUE) {
        WaitNamedPipeA(name, milliseconds);
        pipe = CreateFileA(name, GENERIC_READ | GENERIC_WRITE, 0, 0, OPEN_EXISTING, 0, 0);
        if (pipe == INVALID_HANDLE_VALUE) {
            return FALSE;
        }
    }
    return exchange(pipe, in, in_size, out, out_size, read);
}

BOOL WINAPI CallNamedPipeW(const WCHAR *name, void *in, DWORD in_size, void *out, DWORD out_size, DWORD *read, DWORD milliseconds) {
    HANDLE pipe;
    if (name == 0) {
        CrtUnsupported("CallNamedPipeW", "NULL の名前");
    }
    pipe = CreateFileW(name, GENERIC_READ | GENERIC_WRITE, 0, 0, OPEN_EXISTING, 0, 0);
    if (pipe == INVALID_HANDLE_VALUE) {
        WaitNamedPipeW(name, milliseconds);
        pipe = CreateFileW(name, GENERIC_READ | GENERIC_WRITE, 0, 0, OPEN_EXISTING, 0, 0);
        if (pipe == INVALID_HANDLE_VALUE) {
            return FALSE;
        }
    }
    return exchange(pipe, in, in_size, out, out_size, read);
}
