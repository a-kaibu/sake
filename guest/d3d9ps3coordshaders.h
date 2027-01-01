/* [`d3d9ps3coord.c`] の渡す、座標の宣言の幅を変えた ps_3_0 の標本の命令。 */
static const DWORD texld_2d_x[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_2d_xy[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90030000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_2d_xz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90050000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_2d_xyz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90070000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_2d_xyw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900B0000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_2d_xyzw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_2d_w[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90080000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_2d_y[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90020000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_2d_x[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_2d_xy[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90030000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_2d_xz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90050000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_2d_xyz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90070000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_2d_xyw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900B0000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_2d_xyzw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_2d_w[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90080000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_2d_y[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90020000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_2d_x[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_2d_xy[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90030000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_2d_xz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90050000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_2d_xyz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90070000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_2d_xyw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900B0000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_2d_xyzw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_2d_w[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90080000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_2d_y[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90020000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_2d_x[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_2d_xy[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90030000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_2d_xz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90050000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_2d_xyz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90070000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_2d_xyw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900B0000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_2d_xyzw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_2d_w[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90080000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_2d_y[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90020000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_2d_x[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_2d_xy[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90030000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_2d_xz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90050000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_2d_xyz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90070000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_2d_xyw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900B0000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_2d_xyzw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_2d_w[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90080000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_2d_y[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90020000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_cube_x[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_cube_xy[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90030000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_cube_xz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90050000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_cube_xyz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90070000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_cube_xyw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900B0000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_cube_xyzw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_cube_w[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90080000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_cube_y[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90020000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_cube_x[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_cube_xy[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90030000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_cube_xz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90050000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_cube_xyz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90070000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_cube_xyw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900B0000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_cube_xyzw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_cube_w[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90080000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_cube_y[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90020000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_cube_x[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_cube_xy[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90030000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_cube_xz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90050000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_cube_xyz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90070000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_cube_xyw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900B0000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_cube_xyzw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_cube_w[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90080000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_cube_y[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90020000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_cube_x[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_cube_xy[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90030000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_cube_xz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90050000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_cube_xyz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90070000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_cube_xyw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900B0000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_cube_xyzw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_cube_w[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90080000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_cube_y[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90020000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_cube_x[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_cube_xy[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90030000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_cube_xz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90050000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_cube_xyz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90070000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_cube_xyw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900B0000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_cube_xyzw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_cube_w[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90080000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_cube_y[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90020000u,
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_volume_x[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_volume_xy[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90030000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_volume_xz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90050000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_volume_xyz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90070000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_volume_xyw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900B0000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_volume_xyzw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_volume_w[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90080000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_volume_y[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90020000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_volume_x[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_volume_xy[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90030000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_volume_xz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90050000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_volume_xyz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90070000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_volume_xyw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900B0000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_volume_xyzw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_volume_w[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90080000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_volume_y[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90020000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_volume_x[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_volume_xy[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90030000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_volume_xz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90050000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_volume_xyz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90070000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_volume_xyw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900B0000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_volume_xyzw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_volume_w[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90080000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_volume_y[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90020000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_volume_x[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_volume_xy[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90030000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_volume_xz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90050000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_volume_xyz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90070000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_volume_xyw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900B0000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_volume_xyzw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_volume_w[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90080000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_volume_y[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90020000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_volume_x[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_volume_xy[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90030000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_volume_xz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90050000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_volume_xyz[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90070000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_volume_xyw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900B0000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_volume_xyzw[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_volume_w[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90080000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_volume_y[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90020000u,
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_2d_zw_swizzled[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900C0000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90EE0000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texld_2d_x_replicated[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0002u, 0x90000000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_2d_zw_swizzled[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900C0000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90EE0000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldp_2d_x_replicated[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03010042u, 0x800F0002u, 0x90000000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_2d_zw_swizzled[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900C0000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90EE0000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldb_2d_x_replicated[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03020042u, 0x800F0002u, 0x90000000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_2d_zw_swizzled[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900C0000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90EE0000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldl_2d_x_replicated[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x0300005Fu, 0x800F0002u, 0x90000000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_2d_zw_swizzled[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x900C0000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90EE0000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const DWORD texldd_2d_x_replicated[] = {
    1, 0xFFFF0300u,
    3, 0x0200001Fu, 0x80000005u, 0x90010000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    6, 0x0500005Du, 0x800F0002u, 0x90000000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u,
    3, 0x02000001u, 0x800F0800u, 0x80E40002u,
    1, 0x0000FFFFu,
    0,
};
static const struct {
    const char *name;
    const DWORD *code;
} SHADERS[] = {
    {"texld_2d_x", texld_2d_x},
    {"texld_2d_xy", texld_2d_xy},
    {"texld_2d_xz", texld_2d_xz},
    {"texld_2d_xyz", texld_2d_xyz},
    {"texld_2d_xyw", texld_2d_xyw},
    {"texld_2d_xyzw", texld_2d_xyzw},
    {"texld_2d_w", texld_2d_w},
    {"texld_2d_y", texld_2d_y},
    {"texldp_2d_x", texldp_2d_x},
    {"texldp_2d_xy", texldp_2d_xy},
    {"texldp_2d_xz", texldp_2d_xz},
    {"texldp_2d_xyz", texldp_2d_xyz},
    {"texldp_2d_xyw", texldp_2d_xyw},
    {"texldp_2d_xyzw", texldp_2d_xyzw},
    {"texldp_2d_w", texldp_2d_w},
    {"texldp_2d_y", texldp_2d_y},
    {"texldb_2d_x", texldb_2d_x},
    {"texldb_2d_xy", texldb_2d_xy},
    {"texldb_2d_xz", texldb_2d_xz},
    {"texldb_2d_xyz", texldb_2d_xyz},
    {"texldb_2d_xyw", texldb_2d_xyw},
    {"texldb_2d_xyzw", texldb_2d_xyzw},
    {"texldb_2d_w", texldb_2d_w},
    {"texldb_2d_y", texldb_2d_y},
    {"texldl_2d_x", texldl_2d_x},
    {"texldl_2d_xy", texldl_2d_xy},
    {"texldl_2d_xz", texldl_2d_xz},
    {"texldl_2d_xyz", texldl_2d_xyz},
    {"texldl_2d_xyw", texldl_2d_xyw},
    {"texldl_2d_xyzw", texldl_2d_xyzw},
    {"texldl_2d_w", texldl_2d_w},
    {"texldl_2d_y", texldl_2d_y},
    {"texldd_2d_x", texldd_2d_x},
    {"texldd_2d_xy", texldd_2d_xy},
    {"texldd_2d_xz", texldd_2d_xz},
    {"texldd_2d_xyz", texldd_2d_xyz},
    {"texldd_2d_xyw", texldd_2d_xyw},
    {"texldd_2d_xyzw", texldd_2d_xyzw},
    {"texldd_2d_w", texldd_2d_w},
    {"texldd_2d_y", texldd_2d_y},
    {"texld_cube_x", texld_cube_x},
    {"texld_cube_xy", texld_cube_xy},
    {"texld_cube_xz", texld_cube_xz},
    {"texld_cube_xyz", texld_cube_xyz},
    {"texld_cube_xyw", texld_cube_xyw},
    {"texld_cube_xyzw", texld_cube_xyzw},
    {"texld_cube_w", texld_cube_w},
    {"texld_cube_y", texld_cube_y},
    {"texldp_cube_x", texldp_cube_x},
    {"texldp_cube_xy", texldp_cube_xy},
    {"texldp_cube_xz", texldp_cube_xz},
    {"texldp_cube_xyz", texldp_cube_xyz},
    {"texldp_cube_xyw", texldp_cube_xyw},
    {"texldp_cube_xyzw", texldp_cube_xyzw},
    {"texldp_cube_w", texldp_cube_w},
    {"texldp_cube_y", texldp_cube_y},
    {"texldb_cube_x", texldb_cube_x},
    {"texldb_cube_xy", texldb_cube_xy},
    {"texldb_cube_xz", texldb_cube_xz},
    {"texldb_cube_xyz", texldb_cube_xyz},
    {"texldb_cube_xyw", texldb_cube_xyw},
    {"texldb_cube_xyzw", texldb_cube_xyzw},
    {"texldb_cube_w", texldb_cube_w},
    {"texldb_cube_y", texldb_cube_y},
    {"texldl_cube_x", texldl_cube_x},
    {"texldl_cube_xy", texldl_cube_xy},
    {"texldl_cube_xz", texldl_cube_xz},
    {"texldl_cube_xyz", texldl_cube_xyz},
    {"texldl_cube_xyw", texldl_cube_xyw},
    {"texldl_cube_xyzw", texldl_cube_xyzw},
    {"texldl_cube_w", texldl_cube_w},
    {"texldl_cube_y", texldl_cube_y},
    {"texldd_cube_x", texldd_cube_x},
    {"texldd_cube_xy", texldd_cube_xy},
    {"texldd_cube_xz", texldd_cube_xz},
    {"texldd_cube_xyz", texldd_cube_xyz},
    {"texldd_cube_xyw", texldd_cube_xyw},
    {"texldd_cube_xyzw", texldd_cube_xyzw},
    {"texldd_cube_w", texldd_cube_w},
    {"texldd_cube_y", texldd_cube_y},
    {"texld_volume_x", texld_volume_x},
    {"texld_volume_xy", texld_volume_xy},
    {"texld_volume_xz", texld_volume_xz},
    {"texld_volume_xyz", texld_volume_xyz},
    {"texld_volume_xyw", texld_volume_xyw},
    {"texld_volume_xyzw", texld_volume_xyzw},
    {"texld_volume_w", texld_volume_w},
    {"texld_volume_y", texld_volume_y},
    {"texldp_volume_x", texldp_volume_x},
    {"texldp_volume_xy", texldp_volume_xy},
    {"texldp_volume_xz", texldp_volume_xz},
    {"texldp_volume_xyz", texldp_volume_xyz},
    {"texldp_volume_xyw", texldp_volume_xyw},
    {"texldp_volume_xyzw", texldp_volume_xyzw},
    {"texldp_volume_w", texldp_volume_w},
    {"texldp_volume_y", texldp_volume_y},
    {"texldb_volume_x", texldb_volume_x},
    {"texldb_volume_xy", texldb_volume_xy},
    {"texldb_volume_xz", texldb_volume_xz},
    {"texldb_volume_xyz", texldb_volume_xyz},
    {"texldb_volume_xyw", texldb_volume_xyw},
    {"texldb_volume_xyzw", texldb_volume_xyzw},
    {"texldb_volume_w", texldb_volume_w},
    {"texldb_volume_y", texldb_volume_y},
    {"texldl_volume_x", texldl_volume_x},
    {"texldl_volume_xy", texldl_volume_xy},
    {"texldl_volume_xz", texldl_volume_xz},
    {"texldl_volume_xyz", texldl_volume_xyz},
    {"texldl_volume_xyw", texldl_volume_xyw},
    {"texldl_volume_xyzw", texldl_volume_xyzw},
    {"texldl_volume_w", texldl_volume_w},
    {"texldl_volume_y", texldl_volume_y},
    {"texldd_volume_x", texldd_volume_x},
    {"texldd_volume_xy", texldd_volume_xy},
    {"texldd_volume_xz", texldd_volume_xz},
    {"texldd_volume_xyz", texldd_volume_xyz},
    {"texldd_volume_xyw", texldd_volume_xyw},
    {"texldd_volume_xyzw", texldd_volume_xyzw},
    {"texldd_volume_w", texldd_volume_w},
    {"texldd_volume_y", texldd_volume_y},
    {"texld_2d_zw_swizzled", texld_2d_zw_swizzled},
    {"texld_2d_x_replicated", texld_2d_x_replicated},
    {"texldp_2d_zw_swizzled", texldp_2d_zw_swizzled},
    {"texldp_2d_x_replicated", texldp_2d_x_replicated},
    {"texldb_2d_zw_swizzled", texldb_2d_zw_swizzled},
    {"texldb_2d_x_replicated", texldb_2d_x_replicated},
    {"texldl_2d_zw_swizzled", texldl_2d_zw_swizzled},
    {"texldl_2d_x_replicated", texldl_2d_x_replicated},
    {"texldd_2d_zw_swizzled", texldd_2d_zw_swizzled},
    {"texldd_2d_x_replicated", texldd_2d_x_replicated},
};
#define SHADER_COUNT (sizeof SHADERS / sizeof SHADERS[0])
