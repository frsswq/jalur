/* C-ABI header for libjalur (jalur-cdylib).
   Buffer contract:
   - `input_ptr[0..input_len]` and `out_ptr[0..out_len]` must not overlap.
   - Return value >= 0: exact number of bytes written to `out_ptr`.
   - Return value <= -2: `out_ptr` was too small; allocate `-return_value` bytes and retry.
   - Return value == -1: invalid pointer/UTF-8/JSON or resource limit exceeded. */
#ifndef JALUR_H
#define JALUR_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

extern uint32_t jalur_abi_version(void);
extern uint8_t *jalur_alloc(size_t size, size_t align);
extern void jalur_free(uint8_t *ptr, size_t size, size_t align);
extern int32_t jalur_check_json(const uint8_t *input_ptr, size_t input_len, uint8_t *out_ptr, size_t out_len);
extern int32_t jalur_layout_json(const uint8_t *input_ptr, size_t input_len, uint8_t *out_ptr, size_t out_len);
extern int32_t jalur_render_svg(const uint8_t *input_ptr, size_t input_len, uint8_t *out_ptr, size_t out_len);

#ifdef __cplusplus
}
#endif

#endif /* JALUR_H */
