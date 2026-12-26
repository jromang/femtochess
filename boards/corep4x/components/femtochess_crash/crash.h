// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <stddef.h>
#include <stdint.h>

/* `size` bytes that every reset but a power-on keeps, aligned to a word: NULL if there are fewer. */
uint8_t *fc_crash_memory(size_t size);

/* What ended the firmware: the task that ran, the instruction's address, the reason (NULL when
 * ESP-IDF gives none, as for the task watchdog). Called once, from the panic handler: no lock, no
 * heap. */
typedef void (*fc_crash_handler_t)(const char *task, uint32_t address, const char *reason);

void fc_crash_on_fault(fc_crash_handler_t handler);
