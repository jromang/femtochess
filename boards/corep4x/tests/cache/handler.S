/* QEMU virt in machine mode. Use the actual P4 handler with a register
 * page in RAM. The RAW bits are inputs, CLR records the writes. */
#include "sdkconfig.h"
#include "soc/soc.h"
#include "arbiter.h"
#undef DR_REG_ASSIST_DEBUG_BASE
#define DR_REG_ASSIST_DEBUG_BASE 0x80080000
#include "stall.S.inc"
.section .text
.globl _start
_start:
    li sp, 0x80100000
    li s0, DR_REG_ASSIST_DEBUG_BASE
    li s1, 0
    li s2, 0
    li s3, 0x800
    la a0, failed
    csrw mtvec, a0
    /* Bits 8..11 cover both stack bounds, the adjacent instruction
     * monitor and the data monitor. Test both CPUs independently. */
next:
    sw s1, 4(s0)
    sw s2, 132(s0)
    sw zero, 12(s0)
    sw zero, 140(s0)
    li t0, 35
    li t1, 37
    li t2, 40
    li t3, 45
    mv s4, sp
    la a0, resumed
    csrw mepc, a0
    li a0, 0x1800
    csrs mstatus, a0
    j _assist_debug_handler
_panic_handler:
    li s5, 1
    j verify
resumed:
    li s5, 0
verify:
    bne sp, s4, failed
    li a0, 35
    bne t0, a0, failed
    li a0, 37
    bne t1, a0, failed
    li a0, 40
    bne t2, a0, failed
    li a0, 45
    bne t3, a0, failed
    or a0, s1, s2
    andi a0, a0, 0x300
    snez a0, a0
    bne a0, s5, failed
    and a0, s1, s3
    lw a1, 12(s0)
    bne a0, a1, failed
    and a0, s2, s3
    lw a1, 140(s0)
    bne a0, a1, failed
    li a0, 0x1000
    addi s1, s1, 256
    bltu s1, a0, next
    li s1, 0
    addi s2, s2, 256
    bltu s2, a0, next
    li a1, 0x5555
    j done
.balign 4
failed:
    li a1, 0x13333
done:
    li a0, 0x100000
    sw a1, 0(a0)
    j done
