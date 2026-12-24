/* IME の状態の窓を出す設定 (SPI_SETSHOWIMEUI) を、引数が show なら出す、hide なら出さないにする。設定できれば 0 で終わる。 */
#include "../win.h"

IMPORT BOOL WINAPI SystemParametersInfoA(unsigned action, unsigned param, void *value, unsigned flags);

#define GET_SHOW_IME 0x006E
#define SET_SHOW_IME 0x006F

void entry(void) {
    const char *at = GetCommandLineA();
    char last = 0;
    while (*at != 0) last = *at++;
    BOOL wanted = last == 'w', shown = -1;
    ExitProcess(SystemParametersInfoA(SET_SHOW_IME, (unsigned)wanted, NULL, 0) && SystemParametersInfoA(GET_SHOW_IME, 0, &shown, 0) && shown == wanted ? 0 : 1);
}
