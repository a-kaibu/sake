/* ---- 数学の関数 (tan) -------------------------------------------------------------------- */

#define EDOM 33

/* msvcrt の tan と同じ: double の tan を double へ丸めて返す。x87 の FPTAN (80 ビットの途中の値) で求め、
 * double へ丸める。無限大は不定値 (負の静かな NaN)、NaN はそのまま静かにして返し、どちらも errno を EDOM にする (Windows 実機)。
 * |x| が 2^63 以上 (FPTAN の範囲の外) は、msvcrt の簡約を Windows で測っていないので止める。 */
double tan(double x) {
    unsigned int bits[2];
    unsigned int exponent;
    volatile double result;
    memcpy(bits, &x, sizeof(bits));
    exponent = (bits[1] >> 20) & 0x7FFu;
    if (exponent == 0x7FFu) {
        set_errno(EDOM);
        if ((bits[1] & 0xFFFFFu) == 0 && bits[0] == 0) {
            bits[1] = 0xFFF80000u;
            bits[0] = 0;
        } else {
            bits[1] |= 0x00080000u;
        }
        memcpy((void *)&result, bits, sizeof(bits));
        return result;
    }
    if (exponent >= 0x3FFu + 63u) {
        CrtUnsupported("tan", "絶対値が 2^63 以上の引数");
        return x;
    }
    /* FPTAN は tan を ST(1) に置いて 1 を積む。積んだ 1 を捨て、double へ丸めて書く。 */
    __asm__("fptan\n\tfstp %%st(0)" : "=t"(result) : "0"(x));
    return result;
}
