// Compile with clang -target riscv32 -march=rv32imafc_zba_zbb_zbs -mabi=ilp32f -O3 -S
// Inputs are register values or aligned pointers already checked by the JIT.
typedef unsigned char u8;
typedef unsigned short u16;
typedef unsigned int u32;

int byte_sign(const u8 *p) {
    return (signed char)*p;
}

int word_sign(const u16 *p) {
    return (short)__builtin_bswap16(*p);
}

int move_word(u16 *to, const u16 *from) {
    u16 raw = *from;
    *to = raw;
    return (short)__builtin_bswap16(raw);
}

void copy_long(u32 *to, const u32 *from) {
    *to = __builtin_bswap32(__builtin_bswap32(*from));
}

// Pack C and V from a 68k CMP.B #15,Dn. The JIT also needs the
// sign-extended difference for N and Z and keeps X unchanged.
unsigned cmp_byte_15(u32 d) {
    int a = (signed char)d;
    int difference = a - 15;
    return ((u32)a < 15) | ((difference != (signed char)difference) << 1);
}

int addq_word(u32 d, u32 *cv) {
    int a = (short)d;
    int result = (short)(a + 1);
    *cv = ((u32)result < (u32)a) | ((result < a) << 1);
    return result;
}
