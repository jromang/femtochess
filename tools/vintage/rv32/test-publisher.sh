#!/usr/bin/env bash
# Exercise the actual P4 publisher on RV32 with separate simulated cache
# views. Inject IDF failures without modifying the firmware or the SDK.
set -eu
component=$(cd "$(dirname "$0")/../../../boards/corep4x/components/femtochess_jit" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
mkdir hal soc
# The board-only performance counters are unrelated to publication.
touch soc/cache_reg.h
cat > soc/soc.h <<'HEADER'
#define REG_SET_BIT(reg, mask) ((void)0)
#define REG_READ(reg) 0
HEADER
echo '#define CACHE_LL_L2MEM_NON_CACHE_ADDR(p) uncached' > hal/cache_ll.h
cat > esp_cache.h <<'HEADER'
#include <stddef.h>
#define ESP_OK 0
#define ESP_CACHE_MSYNC_FLAG_DIR_M2C 1
#define ESP_CACHE_MSYNC_FLAG_TYPE_DATA 2
#define ESP_CACHE_MSYNC_FLAG_TYPE_INST 4
extern unsigned char uncached[128];
int esp_cache_msync(void *, size_t, int);
HEADER
cat > esp_ipc.h <<'HEADER'
int esp_ipc_call_blocking(unsigned, void (*)(void *), void *);
HEADER
cat > test.c <<'C'
#undef NDEBUG
#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <string.h>
#include "arenas.h"
#include "esp_cache.h"
#include "esp_ipc.h"

bool femto_publish_code_both_cores(void *, const void *, size_t);
unsigned char uncached[128];
static int calls, fail, synced;
static size_t expected;
static void *destination;

int esp_ipc_call_blocking(unsigned core, void (*sync)(void *), void *arg)
{
    assert(calls == 2 && core == synced && core < 2);
    if (fail == 4 + core) return -1;
    sync(arg);
    ++synced;
    return ESP_OK;
}

int esp_cache_msync(void *addr, size_t span, int flags)
{
    assert(addr == destination && span == expected);
    int kind = ++calls == 1 ? ESP_CACHE_MSYNC_FLAG_TYPE_DATA : ESP_CACHE_MSYNC_FLAG_TYPE_INST;
    assert(flags == (ESP_CACHE_MSYNC_FLAG_DIR_M2C | kind));
    if (fail == calls) return -1;
    if (calls == 1) {
        memcpy(addr, uncached, span);
        if (fail == 3) *(unsigned char *)addr ^= 1;
    }
    return ESP_OK;
}

int main(void)
{
    uint32_t words[17] = {0x8067};
    assert(!femto_publish_code_both_cores(femto_regions, words, 0));
    assert(!femto_publish_code_both_cores(femto_regions, words, 7));
    assert(!femto_publish_code_both_cores(femto_traces + 4, words, 4));
    assert(!femto_publish_code_both_cores(femto_regions, words, SIZE_MAX - 3));
    assert(!femto_publish_code_both_cores(femto_regions + sizeof femto_regions - 64, words, 68));
    assert(!femto_publish_code_both_cores(femto_traces + sizeof femto_traces - 64, words, 68));
    assert(calls == 0);

    destination = femto_traces + sizeof femto_traces - 64;
    expected = 64;
    for (fail = 0; fail <= 5; fail++) {
        calls = synced = 0;
        assert(femto_publish_code_both_cores(destination, words, 4) == (fail == 0));
        assert(calls == ((fail == 1 || fail == 3) ? 1 : 2));
        assert(synced == (fail == 0 ? 2 : fail == 5 ? 1 : 0));
    }
    calls = fail = synced = 0;
    destination = femto_regions + sizeof femto_regions - 128;
    expected = 128;
    assert(femto_publish_code_both_cores(destination, words, sizeof words));
    assert(calls == 2 && synced == 2 && memcmp(destination, words, sizeof words) == 0);
}
C
zig cc -target riscv32-linux-musl -O2 -I. -I"$component" test.c "$component/arenas.c" -o test
qemu-riscv32 ./test
