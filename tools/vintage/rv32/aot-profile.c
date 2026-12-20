// QEMU user-mode, single-thread 68k harness. Count destinations reached
// through the JIT dispatcher's JR s0, excluding direct branches.
#include <qemu-plugin.h>
#include <stdio.h>
#include <stdlib.h>

QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
struct block {
    uint64_t address, visits;
    uint64_t fallthrough, next, taken, skipped;
    int dispatch;
};
static struct block blocks[262144];
static size_t used;
static struct block *previous;

static void execute(unsigned int cpu, void *data) {
    struct block *b = data;
    if (previous && previous->dispatch) b->visits++;
    if (previous && previous->fallthrough) {
        if (previous->fallthrough == b->address) {
            previous->skipped++;
        } else {
            previous->next = b->address;
            previous->taken++;
        }
    }
    previous = b;
}

static void translate(struct qemu_plugin_tb *tb, void *unused) {
    if (used == sizeof blocks / sizeof *blocks) abort();
    struct block *b = &blocks[used++];
    b->address = qemu_plugin_tb_vaddr(tb);
    size_t i = qemu_plugin_tb_n_insns(tb) - 1;
    unsigned char bytes[4] = {0};
    struct qemu_plugin_insn *last = qemu_plugin_tb_get_insn(tb, i);
    size_t n = qemu_plugin_insn_data(last, bytes, sizeof bytes);
    // B-type and C.BEQZ / C.BNEZ. Record both successors even if only
    // one was visited. Guest branches can be inverted by the linker.
    if ((n == 4 && (bytes[0] & 127) == 0x63) ||
        (n == 2 && (bytes[0] & 3) == 1 && (bytes[1] & 0xc0) == 0xc0))
        b->fallthrough = qemu_plugin_insn_vaddr(last) + n;
    b->dispatch = (n == 2 && bytes[0] == 2 && bytes[1] == 0x84)
        || (n == 4 && bytes[0] == 0x67 && !bytes[1] && bytes[2] == 4 && !bytes[3]);
    qemu_plugin_register_vcpu_tb_exec_cb(tb, execute, QEMU_PLUGIN_CB_NO_REGS, b);
}

static void done(void *data) {
    for (size_t i = 0; i < used; ++i) {
        struct block *b = &blocks[i];
        if (b->fallthrough && (b->taken || b->skipped))
            fprintf(stderr, "edge %llu %llu %llu %llu\n",
                    (unsigned long long)b->fallthrough, (unsigned long long)b->next,
                    (unsigned long long)b->skipped, (unsigned long long)b->taken);
    }
    for (size_t i = 0; i < used; ++i)
        if (blocks[i].visits)
            fprintf(stderr, "dispatch %llu %llu\n", (unsigned long long)blocks[i].address,
                    (unsigned long long)blocks[i].visits);
}

QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id, const qemu_info_t *info,
                                            int argc, char **argv) {
    qemu_plugin_register_vcpu_tb_trans_cb(id, translate, NULL);
    qemu_plugin_register_atexit_cb(id, done, NULL);
    return 0;
}
