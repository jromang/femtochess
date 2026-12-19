#pragma once

// These bounds also define the PMP intervals. The publisher checks the
// actual C arrays independently of the Rust allocator's capacity.
extern uint8_t femto_traces[32 * 1024];
extern uint8_t femto_regions[2 * 1024 * 1024];
