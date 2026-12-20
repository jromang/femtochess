// Single-vCPU RV32 first-move bench. Model only the executed search blocks.
// 16 KiB, four ways, 64-byte lines, LRU within each of the 64 sets.
#include <qemu-plugin.h>
#include <stdint.h>
#include <stdio.h>

QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;

struct block {
  uint32_t first, last;
  unsigned instructions, size;
};
static GPtrArray *blocks;
static unsigned markers;
static uint32_t lines[64][4];
static uint64_t misses, instructions, bytes;

static void mark(unsigned cpu, int64_t number, uint64_t fd, uint64_t buf,
                 uint64_t len, uint64_t a4, uint64_t a5, uint64_t a6,
                 uint64_t a7, uint64_t a8, void *data) {
  if (number == 64 && fd == 1)
    markers++;
}

static void execute(unsigned cpu, void *data) {
  if (markers != 5)
    return;
  const struct block *block = data;
  instructions += block->instructions;
  bytes += block->size;
  for (uint32_t line = block->first; line <= block->last; line++) {
    uint32_t *set = lines[line & 63];
    if (set[0] == line)
      continue;
    if (set[1] != line) {
      if (set[2] != line) {
        if (set[3] != line)
          misses++;
        set[3] = set[2];
      }
      set[2] = set[1];
    }
    set[1] = set[0];
    set[0] = line;
  }
}

static void translate(struct qemu_plugin_tb *tb, void *data) {
  unsigned n = qemu_plugin_tb_n_insns(tb);
  unsigned size = 0;
  uint64_t pc = qemu_plugin_tb_vaddr(tb);
  for (unsigned i = 0; i < n; i++)
    size += qemu_plugin_insn_size(qemu_plugin_tb_get_insn(tb, i));
  struct block *b = g_new(struct block, 1);
  *b = (struct block){pc / 64, (pc + size - 1) / 64, n, size};
  g_ptr_array_add(blocks, b);
  qemu_plugin_register_vcpu_tb_exec_cb(tb, execute, QEMU_PLUGIN_CB_NO_REGS, b);
}

static void done(void *data) {
  if (markers == 7)
    fprintf(stderr, "ins %" G_GUINT64_FORMAT " bytes %" G_GUINT64_FORMAT
                    " miss %" G_GUINT64_FORMAT "\n", instructions, bytes, misses);
  else
    fprintf(stderr, "expected seven first-move markers, saw %u\n", markers);
  g_ptr_array_free(blocks, TRUE);
}

QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id,
                                           const qemu_info_t *info, int argc,
                                           char **argv) {
  if (info->system_emulation)
    return -1;
  for (unsigned i = 0; i < 64; i++)
    for (unsigned j = 0; j < 4; j++)
      lines[i][j] = UINT32_MAX;
  blocks = g_ptr_array_new_with_free_func(g_free);
  qemu_plugin_register_vcpu_tb_trans_cb(id, translate, NULL);
  qemu_plugin_register_vcpu_syscall_cb(id, mark, NULL);
  qemu_plugin_register_atexit_cb(id, done, NULL);
  return 0;
}
