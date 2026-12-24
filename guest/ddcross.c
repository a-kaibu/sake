/* ビデオメモリの面から、ビデオメモリの形式の違う面への転送。 */
#include "ddcross.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    cross("ddcross: start\r\n", 0, "ddcross: exit\r\n");
    ExitProcess(42);
}
