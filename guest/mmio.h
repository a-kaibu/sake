/* mmio のゲストが使う winmm の宣言と、答えを書く道具。SDK のヘッダには依存しない。 */
#ifndef SAKE_GUEST_MMIO_H
#define SAKE_GUEST_MMIO_H

#include "out.h"
#include "winmm.h"

typedef void *HMMIO;

/* mmsystem.h の構造体は 1 バイト詰め。番地の欄は x64 で 8 バイト。 */
#pragma pack(push, 1)
typedef struct {
    DWORD flags;
    DWORD io_proc_code;
    void *io_proc;
    UINT error_ret;
    HANDLE task;
    LONG buffer_size;
    BYTE *buffer;
    BYTE *next;
    BYTE *end_read;
    BYTE *end_write;
    LONG buffer_offset;
    LONG disk_offset;
    DWORD info[3];
    DWORD reserved1;
    DWORD reserved2;
    HMMIO mmio;
} MMIOINFO;
#pragma pack(pop)
_Static_assert(sizeof(MMIOINFO) == (sizeof(void *) == 8 ? 100 : 72), "MMIOINFO");

typedef struct {
    DWORD id;
    DWORD size;
    DWORD type;
    DWORD offset;
    DWORD flags;
} MMCKINFO;

typedef LRESULT(CALLBACK *MMIOPROC)(MMIOINFO *info, UINT message, LPARAM first, LPARAM second);

IMPORT HMMIO WINAPI mmioOpenA(char *name, MMIOINFO *info, DWORD flags);
IMPORT HMMIO WINAPI mmioOpenW(unsigned short *name, MMIOINFO *info, DWORD flags);
IMPORT MMRESULT WINAPI mmioClose(HMMIO mmio, UINT flags);
IMPORT LONG WINAPI mmioRead(HMMIO mmio, void *buffer, LONG count);
IMPORT LONG WINAPI mmioWrite(HMMIO mmio, const void *buffer, LONG count);
IMPORT LONG WINAPI mmioSeek(HMMIO mmio, LONG offset, int origin);
IMPORT MMRESULT WINAPI mmioGetInfo(HMMIO mmio, MMIOINFO *info, UINT flags);
IMPORT MMRESULT WINAPI mmioSetInfo(HMMIO mmio, const MMIOINFO *info, UINT flags);
IMPORT MMRESULT WINAPI mmioSetBuffer(HMMIO mmio, void *buffer, LONG size, UINT flags);
IMPORT MMRESULT WINAPI mmioFlush(HMMIO mmio, UINT flags);
IMPORT MMRESULT WINAPI mmioAdvance(HMMIO mmio, MMIOINFO *info, UINT flags);
IMPORT MMRESULT WINAPI mmioDescend(HMMIO mmio, MMCKINFO *chunk, const MMCKINFO *parent, UINT flags);
IMPORT MMRESULT WINAPI mmioAscend(HMMIO mmio, MMCKINFO *chunk, UINT flags);
IMPORT MMRESULT WINAPI mmioCreateChunk(HMMIO mmio, MMCKINFO *chunk, UINT flags);
IMPORT MMIOPROC WINAPI mmioInstallIOProcA(DWORD code, MMIOPROC proc, DWORD flags);
IMPORT LRESULT WINAPI mmioSendMessage(HMMIO mmio, UINT message, LPARAM first, LPARAM second);
IMPORT DWORD WINAPI mmioStringToFOURCCA(LPCSTR text, UINT flags);
IMPORT DWORD WINAPI mmioStringToFOURCCW(const unsigned short *text, UINT flags);

#define MARK 1234u
#define FOURCC(a, b, c, d) ((DWORD)(BYTE)(a) | ((DWORD)(BYTE)(b) << 8) | ((DWORD)(BYTE)(c) << 16) | ((DWORD)(BYTE)(d) << 24))
#define MMIO_TOUPPER 0x10u
#define MMIO_FINDCHUNK 0x10u
#define MMIO_FINDRIFF 0x20u
#define MMIO_FINDLIST 0x40u
#define MMIO_CREATERIFF 0x20u
#define MMIO_CREATELIST 0x40u
#define MMIO_READ 0u
#define MMIO_WRITE 1u
#define MMIO_READWRITE 2u

static inline void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

/* 名前・答え・最後のエラー (呼び手が呼び出しの前に MARK にしておく)。行は終えない。 */
static inline void answer(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put_value(name, got);
    put_value(" error", error);
}

static inline void put_chunk(const MMCKINFO *info) {
    put_value(" id", info->id);
    put_value(" size", info->size);
    put_value(" type", info->type);
    put_value(" offset", info->offset);
    put_value(" flags", info->flags);
}

#endif
