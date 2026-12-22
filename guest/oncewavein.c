/* waveOutGetNumDevs の後の、プロセスで初めの waveInGetNumDevs の最後のエラー。装置の数は機械で違うので書かない。 */
#include "out.h"

IMPORT DWORD WINAPI waveInGetNumDevs(void);
IMPORT DWORD WINAPI waveOutGetNumDevs(void);

static void error(const char *name) {
    DWORD value = GetLastError();
    line(name, value);
    SetLastError(1234u);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(1234u);
    waveOutGetNumDevs();
    error("out");
    waveOutGetNumDevs();
    error("out");
    waveInGetNumDevs();
    error("in");
    waveInGetNumDevs();
    error("in");
    waveOutGetNumDevs();
    error("out");
    ExitProcess(42);
}
