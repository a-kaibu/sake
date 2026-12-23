/* システムメモリの面から、ビデオメモリの形式の違う面への転送。 */
#include "ddcross.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    cross("ddupload: start\r\n", 1, "ddupload: exit\r\n");
    ExitProcess(42);
}
