/*
 * 位置を渡した読み書きの結果 (kernelbase.dll の一部): kernel32 の GetOverlappedResult と GetOverlappedResultEx。OVERLAPPED の欄を
 * 読むだけで答えられるので、済んだ読み書きの結果はゲストの外へ出ずに返す。測った決まりは docs/measured/kernel32.md の位置を渡す
 * 読み書きの章。
 */
typedef unsigned int DWORD;
typedef int BOOL;
typedef void *HANDLE;

#define WINAPI __stdcall
/* 証明 (guest/crt/proofs/overlapped.c) は、互換層の口を自分で置く。 */
#ifdef SAKE_PROOF
#define IMPORT
#else
#define IMPORT __declspec(dllimport)
#endif
#define TRUE 1
#define FALSE 0
#define INFINITE 0xFFFFFFFFu

#define ERROR_IO_INCOMPLETE 996u
#define WAIT_OBJECT_0 0u
#define WAIT_FAILED 0xFFFFFFFFu
#define STATUS_PENDING 0x103u

typedef struct {
    volatile DWORD internal;
    volatile DWORD internal_high;
    DWORD offset;
    DWORD offset_high;
    HANDLE event;
} OVERLAPPED;

IMPORT DWORD WINAPI WaitForSingleObjectEx(HANDLE handle, DWORD milliseconds, BOOL alertable);
IMPORT void WINAPI CrtUnsupported(const char *api, const char *what);
void WINAPI SetLastError(DWORD code);

/* 測った NTSTATUS と最後のエラー (guest/asyncio.golden の made.status と result)。 */
static const struct {
    DWORD status;
    DWORD error;
} ERRORS[] = {
    {0u, 0u},              {STATUS_PENDING, 997u}, {0x40000000u, 698u}, {0x80000005u, 234u}, {0xC0000005u, 998u}, {0xC0000008u, 6u},
    {0xC0000011u, 38u},    {0xC0000022u, 5u},      {0xC0000054u, 33u},  {0xC00000AEu, 231u}, {0xC00000B0u, 233u}, {0xC0000120u, 995u}, {0xC000014Bu, 109u},
};

/* 測った番号 status の最後のエラー。測っていない番号では実行を止める。 */
static DWORD error_of(DWORD status) {
    for (DWORD at = 0; at < sizeof ERRORS / sizeof ERRORS[0]; at++) {
        if (ERRORS[at].status == status) {
            return ERRORS[at].error;
        }
    }
    CrtUnsupported("GetOverlappedResult", "測っていない NTSTATUS の結果");
    return 0;
}

BOOL WINAPI GetOverlappedResultEx(HANDLE file, OVERLAPPED *overlapped, DWORD *count, DWORD milliseconds, BOOL alertable) {
    DWORD status = overlapped->internal;
    if (status == STATUS_PENDING) {
        DWORD waited;
        if (milliseconds == 0) {
            SetLastError(ERROR_IO_INCOMPLETE);
            return FALSE;
        }
        waited = WaitForSingleObjectEx(overlapped->event ? overlapped->event : file, milliseconds, alertable);
        if (waited == WAIT_FAILED) {
            return FALSE;
        }
        if (waited != WAIT_OBJECT_0) {
            SetLastError(waited);
            return FALSE;
        }
        status = overlapped->internal;
    }
    *count = overlapped->internal_high;
    SetLastError(error_of(status));
    return (int)status >= 0;
}

BOOL WINAPI GetOverlappedResult(HANDLE file, OVERLAPPED *overlapped, DWORD *count, BOOL wait) {
    return GetOverlappedResultEx(file, overlapped, count, wait ? INFINITE : 0, FALSE);
}
