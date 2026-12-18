#include <qemu-plugin.h>
#include <stdio.h>
QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
static qemu_plugin_u64 instructions;
static void mark(unsigned int cpu, int64_t number, uint64_t fd, uint64_t buf,
                 uint64_t len, uint64_t a4, uint64_t a5, uint64_t a6,
                 uint64_t a7, uint64_t a8, void *data) {
  if (number == 64 && fd == 1)
    fprintf(stderr, "%lu ", qemu_plugin_u64_sum(instructions));
}
static void translate(struct qemu_plugin_tb *tb, void *u) {
  qemu_plugin_register_vcpu_tb_exec_inline_per_vcpu(
      tb, QEMU_PLUGIN_INLINE_ADD_U64, instructions, qemu_plugin_tb_n_insns(tb));
}
QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id,
                                           const qemu_info_t *info, int argc,
                                           char **argv) {
  instructions = qemu_plugin_scoreboard_u64(qemu_plugin_scoreboard_new(8));
  qemu_plugin_register_vcpu_tb_trans_cb(id, translate, NULL);
  qemu_plugin_register_vcpu_syscall_cb(id, mark, NULL);
  return 0;
}
