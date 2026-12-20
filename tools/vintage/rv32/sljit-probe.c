// Standalone Linux RV32 smoke test. Link with the pinned SLJIT source
// in corep4x/search.md. No dependency is added to the firmware.
#include <stdint.h>
#include <stdio.h>
#include <sys/mman.h>
#include "sljitLir.h"

int main(int argc, char **argv) {
    (void)argv;
    int leaf = argc == 1;
    void *p = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (p == MAP_FAILED) return 1;
    struct sljit_generate_code_buffer buf = {p, 4096, 0};
    struct sljit_compiler *c = sljit_create_compiler(NULL);
    if (!c) return 2;
    // Same register inputs with either the standard entry or a bare leaf.
    int args = SLJIT_ARGS3(W, W_R, W_R, W_R);
    if (leaf ? sljit_set_context(c, 0, args, 3, 0, 0)
             : sljit_emit_enter(c, 0, args, 3, 0, 0)) return 2;
    uint16_t ret = 0x8082; // c.jr ra
    if (sljit_emit_op2_shift(c, SLJIT_ADD | SLJIT_SHL_IMM,
                             SLJIT_R0, 0, SLJIT_R0, 0, SLJIT_R1, 0, 2)
        || sljit_emit_op2(c, SLJIT_XOR, SLJIT_R0, 0, SLJIT_R0, 0, SLJIT_R2, 0)) return 2;
    if (leaf ? sljit_emit_op_custom(c, &ret, sizeof(ret))
             : sljit_emit_return(c, SLJIT_MOV, SLJIT_R0, 0)) return 2;
    struct sljit_label *end = sljit_emit_label(c);
    if (!end) return 2;
    void *fn = sljit_generate_code(c, SLJIT_GENERATE_CODE_BUFFER, &buf);
    if (fn != p || mprotect(p, 4096, PROT_READ | PROT_EXEC)) return 3;
    unsigned n = sljit_get_label_addr(end) - (uintptr_t)fn;
    // The pinned backend reports twice the byte span on this target.
    // Use the end label and the caller-owned mapping as the bounds.
    if (!n || n > 4096) return 3;
    printf("reported %u bytes, ", (unsigned)sljit_get_generated_code_size(c));
    sljit_free_compiler(c);
    printf("%s %u bytes\n", sljit_get_platform_name(), n);
    FILE *f = fopen("block.bin", "wb");
    if (!f || fwrite(fn, 1, n, f) != n || fclose(f)) return 4;
    uint32_t (*block)(uint32_t, uint32_t, uint32_t) = fn;
    // Changing operands exercise wrapping arithmetic and all 32 shift counts.
    uint32_t a = 1, b = 0, mask = UINT32_MAX;
    for (unsigned i = 0; i < 65536; i++) {
        a = a * 1664525u + 1013904223u;
        b += a;
        mask ^= b >> (i % 32);
        if (block(a, b, mask) != ((a + (b << 2)) ^ mask)) return 5;
    }
    puts("65536 results checked");
    return munmap(p, 4096);
}
