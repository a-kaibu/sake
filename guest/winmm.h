/* audio のゲストが使う winmm の宣言。SDK のヘッダには依存しない。 */
#ifndef SAKE_GUEST_WINMM_H
#define SAKE_GUEST_WINMM_H

#include "user.h"

typedef void *HWAVEOUT;
typedef unsigned int MMRESULT;
typedef unsigned short WORD;
typedef unsigned char BYTE;
typedef __SIZE_TYPE__ DWORD_PTR;

typedef struct {
    WORD format_tag;
    WORD channels;
    DWORD samples_per_sec;
    DWORD avg_bytes_per_sec;
    WORD block_align;
    WORD bits_per_sample;
    WORD size;
} WAVEFORMATEX;

typedef struct wavehdr {
    char *data;
    DWORD buffer_length;
    DWORD bytes_recorded;
    DWORD_PTR user;
    DWORD flags;
    DWORD loops;
    struct wavehdr *next;
    DWORD_PTR reserved;
} WAVEHDR;

typedef struct {
    UINT type;
    DWORD value;
    DWORD extra;
} MMTIME;

typedef void(CALLBACK *WAVEOUTPROC)(HWAVEOUT, UINT, DWORD_PTR, DWORD_PTR, DWORD_PTR);

#define WAVE_MAPPER 0xFFFFFFFFu
#define WAVE_FORMAT_PCM 1
#define WAVE_FORMAT_QUERY 0x00000001u
#define CALLBACK_NULL 0x00000000u
#define CALLBACK_WINDOW 0x00010000u
#define CALLBACK_FUNCTION 0x00030000u
#define CALLBACK_EVENT 0x00050000u
#define WHDR_DONE 0x00000001u
#define WHDR_PREPARED 0x00000002u
#define WHDR_INQUEUE 0x00000010u
#define TIME_MS 0x0001u
#define TIME_SAMPLES 0x0002u
#define TIME_BYTES 0x0004u
#define WOM_OPEN 0x3BBu
#define WOM_CLOSE 0x3BCu
#define WOM_DONE 0x3BDu

IMPORT UINT WINAPI waveOutGetNumDevs(void);
IMPORT MMRESULT WINAPI waveOutOpen(HWAVEOUT *out, UINT device, const WAVEFORMATEX *format, DWORD_PTR callback,
                                   DWORD_PTR instance, DWORD flags);
IMPORT MMRESULT WINAPI waveOutClose(HWAVEOUT wave);
IMPORT MMRESULT WINAPI waveOutPrepareHeader(HWAVEOUT wave, WAVEHDR *header, UINT size);
IMPORT MMRESULT WINAPI waveOutUnprepareHeader(HWAVEOUT wave, WAVEHDR *header, UINT size);
IMPORT MMRESULT WINAPI waveOutWrite(HWAVEOUT wave, WAVEHDR *header, UINT size);
IMPORT MMRESULT WINAPI waveOutPause(HWAVEOUT wave);
IMPORT MMRESULT WINAPI waveOutRestart(HWAVEOUT wave);
IMPORT MMRESULT WINAPI waveOutReset(HWAVEOUT wave);
IMPORT MMRESULT WINAPI waveOutGetPosition(HWAVEOUT wave, MMTIME *time, UINT size);

#endif
