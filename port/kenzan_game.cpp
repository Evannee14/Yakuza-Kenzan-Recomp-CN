/* Ryu ga Gotoku Kenzan! (BLJM-60064): the title hooks the runner (main.cpp, from the inFAMOUS 2
 * port base) calls. Kenzan needs none of inFAMOUS 2's GPU passes, clock log or community patches,
 * so they are empty here. */
#include <cstdint>
#include "text_patch.h"
extern "C" void infamous2_gpu_light_install(void) {}
extern "C" void infamous2_gpu_ssao_install(void) {}
extern "C" void infamous2_edge_watch_install(void) {}
extern "C" void infamous2_gclock_frame(void) {}
/* Right after the executable is loaded: PS3_TEXT_PATCH's [EBOOT] section (a translation's
 * in-program text, e.g. the Chinese patch over the Japanese executable; engine runtime/prx/text_patch.h). */
extern "C" void infamous2_apply_patches(const char*) { ps3_text_patch_apply("EBOOT", 0); }
extern "C" void infamous2_apply_aspect(const char*) {}
