// json_util.h — tiny helpers for pulling string fields and numbers out of the
// small, flat JSON frames the Lyra server sends ({type, text, audio, ...}).
//
// These are NOT a general JSON parser; they handle exactly the flat objects on
// the /ws wire. String values are decoded for \" \\ \/ \n \r \t and \uXXXX.
#pragma once
#include <stddef.h>
#include <stdint.h>

// Appends the decoded value of `key` (a top-level string field) to `out`,
// NUL-terminating. Returns true if the key was found. `outCap` must be >= 1.
// If the value is longer than outCap-1 it is truncated (returns false).
bool jsonGetString(const char *json, size_t len, const char *key,
                   char *out, size_t outCap);

// Same, but decodes base64 into a freshly malloc'd buffer. Returns nullptr if
// the key is missing / not a string / allocation fails. Sets *outLen.
uint8_t *jsonGetBase64(const char *json, size_t len, const char *key,
                       size_t *outLen);

// Base64 decode in place into `dst` (dstCap bytes). Returns decoded length.
size_t base64Decode(const char *src, size_t srcLen, uint8_t *dst, size_t dstCap);
