/* ビデオメモリの面から、システムメモリの形式の違う面への転送。 */
#include "ddcross.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    cross("ddreadback: start\r\n", 2, "ddreadback: exit\r\n");
    ExitProcess(42);
}
