/*
 * 性能の契約の waveOut のゲスト (waveoutloop): frames.txt の回数だけ、バッファを用意して送り、位置を読み、止めて戻す。
 * 1 回あたりの確保の回数を、回数の違う二つの実行の差で測る (contracts/allocs.rs)。
 */
#include "winmm.h"
#include "out.h"

/* frames.txt の十進の数。 */
static DWORD frames(void) {
    char text[16];
    DWORD read = 0, count = 0, i;
    HANDLE file = CreateFileA("frames.txt", GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    if (file == INVALID_HANDLE_VALUE || !ReadFile(file, text, sizeof(text), &read, NULL)) {
        ExitProcess(1);
    }
    CloseHandle(file);
    for (i = 0; i < read && text[i] >= '0' && text[i] <= '9'; i++) {
        count = count * 10 + (DWORD)(text[i] - '0');
    }
    return count;
}

static short samples[800];

void entry(void) {
    DWORD i, count = frames();
    HWAVEOUT wave;
    static WAVEHDR header;
    WAVEFORMATEX format = {1, 1, 8000, 16000, 2, 16, 0};
    if (waveOutOpen(&wave, 0xFFFFFFFFu, &format, 0, 0, 0) != 0) {
        ExitProcess(2);
    }
    header.data = (char *)samples;
    header.buffer_length = sizeof samples;
    for (i = 0; i < count; i++) {
        MMTIME time;
        time.type = 4;
        header.flags = 0;
        if (waveOutPrepareHeader(wave, &header, sizeof header) != 0 || waveOutWrite(wave, &header, sizeof header) != 0) {
            ExitProcess(3);
        }
        waveOutGetPosition(wave, &time, sizeof time);
        waveOutReset(wave);
        if (waveOutUnprepareHeader(wave, &header, sizeof header) != 0) {
            ExitProcess(4);
        }
    }
    ExitProcess(42);
}
