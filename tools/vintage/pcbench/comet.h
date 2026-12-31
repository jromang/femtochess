/* Included before instruction dispatch in the 86Box 6.0 interpreter.
   The guest prints and erases its search label with the same string
   routine. The source pointer and caller distinguish the two writes. */
{
    extern unsigned long long comet_begin, comet_end, comet_first, comet_second;
    if (cpu_state.pc == 0x4b23c && ESI == 0x12841a && EAX == 0) {
        if (ESP == 0x1fcbe4) {
            comet_begin = tsc;
            comet_end = comet_first = comet_second = 0;
        } else if (ESP == 0x1fcbb4 && comet_begin && !comet_end) {
            comet_end = tsc;
        }
    }
    if (comet_begin && !comet_end) {
        if (cpu_state.pc == 0x1585f) comet_first++;
        if (cpu_state.pc == 0x1687c) comet_second++;
    }
}
