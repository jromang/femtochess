// QEMU user-mode V5 probe for FIRST_MOVE with V5_PARALLEL enabled.
// Count native entries and both sides of the exchange separately from spin waits.
#include <qemu-plugin.h>
#include <inttypes.h>
#include <stdio.h>

QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
static qemu_plugin_u64 main_entries, sub_entries, requests, replies;
static uint64_t main_start, sub_start, request_start, reply_start;
static unsigned marker;

static void mark(unsigned cpu, int64_t number, uint64_t fd, uint64_t buf,
                 uint64_t len, uint64_t a4, uint64_t a5, uint64_t a6,
                 uint64_t a7, uint64_t a8, void *data) {
    // The main thread writes phase markers with the worker joined.
    if (number != 64 || fd != 1) return;
    if (++marker == 5) {
        main_start = qemu_plugin_u64_sum(main_entries);
        sub_start = qemu_plugin_u64_sum(sub_entries);
        request_start = qemu_plugin_u64_sum(requests);
        reply_start = qemu_plugin_u64_sum(replies);
    } else if (marker == 6) {
        fprintf(stderr, "V5 search: main=%" PRIu64 " sub=%" PRIu64
                " requests=%" PRIu64 " replies=%" PRIu64 "\n",
                qemu_plugin_u64_sum(main_entries) - main_start,
                qemu_plugin_u64_sum(sub_entries) - sub_start,
                qemu_plugin_u64_sum(requests) - request_start,
                qemu_plugin_u64_sum(replies) - reply_start);
    }
}

static void translate(struct qemu_plugin_tb *tb, void *data) {
    // Restrict the probe to dynamically mapped code beyond the static ELF.
    if (qemu_plugin_tb_vaddr(tb) < qemu_plugin_end_code()) return;
    for (size_t i = 0; i < qemu_plugin_tb_n_insns(tb); ++i) {
        struct qemu_plugin_insn *insn = qemu_plugin_tb_get_insn(tb, i);
        uint32_t word;
        if (qemu_plugin_insn_data(insn, &word, sizeof word) != sizeof word) continue;
        qemu_plugin_u64 counter;
        switch (GUINT32_FROM_LE(word)) {
        // First JAL skips the guest dispatch table (two bytes per guest byte).
        case 0x0041606f: counter = main_entries; break; // 0xb000 guest bytes
        case 0x0041006f: counter = sub_entries; break;  // 0x8000 guest bytes
        // The two release fences now have different stores after them.
        case 0x0080a023: counter = requests; break;    // sw x8, 0(x1)
        case 0x0070a023: counter = replies; break;     // sw x7, 0(x1)
        default: continue;
        }
        qemu_plugin_register_vcpu_insn_exec_inline_per_vcpu(
            insn, QEMU_PLUGIN_INLINE_ADD_U64, counter, 1);
    }
}

QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id, const qemu_info_t *info,
                                            int argc, char **argv) {
    main_entries = qemu_plugin_scoreboard_u64(qemu_plugin_scoreboard_new(8));
    sub_entries = qemu_plugin_scoreboard_u64(qemu_plugin_scoreboard_new(8));
    requests = qemu_plugin_scoreboard_u64(qemu_plugin_scoreboard_new(8));
    replies = qemu_plugin_scoreboard_u64(qemu_plugin_scoreboard_new(8));
    qemu_plugin_register_vcpu_tb_trans_cb(id, translate, NULL);
    qemu_plugin_register_vcpu_syscall_cb(id, mark, NULL);
    return 0;
}
