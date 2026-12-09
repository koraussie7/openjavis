// json_util.cpp — see json_util.h.
#include "json_util.h"
#include <stdlib.h>
#include <string.h>

// Finds `"key"` at top level (depth 0) and points *valStart at the opening quote
// of its string value. Returns false if absent or not a string.
static bool findStringValue(const char *json, size_t len, const char *key,
                            size_t *valStart) {
  size_t keyLen = strlen(key);
  int depth = 0;
  bool inStr = false, esc = false;

  for (size_t i = 0; i + 1 < len; i++) {
    char c = json[i];
    if (inStr) {
      if (esc) { esc = false; continue; }
      if (c == '\\') { esc = true; continue; }
      if (c == '"') { inStr = false; }
      continue;
    }
    if (c == '"') {
      // Start of a string token. Is it our key?
      if (depth == 0 && i + 1 + keyLen < len &&
          memcmp(json + i + 1, key, keyLen) == 0 && json[i + 1 + keyLen] == '"') {
        size_t j = i + 2 + keyLen;
        // Skip whitespace to the colon, then whitespace to the value.
        while (j < len && (json[j] == ' ' || json[j] == '\t')) j++;
        if (j >= len || json[j] != ':') continue;
        j++;
        while (j < len && (json[j] == ' ' || json[j] == '\t')) j++;
        if (j < len && json[j] == '"') { *valStart = j; return true; }
        return false;
      }
      inStr = true;
      continue;
    }
    if (c == '{' || c == '[') depth++;
    else if (c == '}' || c == ']') depth--;
  }
  return false;
}

// Copies/decodes the string starting at the opening quote `q` into out.
// Returns the index just past the closing quote, or len if unterminated.
static size_t decodeString(const char *json, size_t len, size_t q,
                           char *out, size_t outCap, bool *truncated) {
  size_t o = 0;
  *truncated = false;
  for (size_t i = q + 1; i < len; i++) {
    char c = json[i];
    if (c == '"') return i + 1;
    if (c == '\\' && i + 1 < len) {
      i++;
      char e = json[i];
      switch (e) {
        case 'n': c = '\n'; break;
        case 'r': c = '\r'; break;
        case 't': c = '\t'; break;
        case 'b': c = '\b'; break;
        case 'f': c = '\f'; break;
        case '/': c = '/'; break;
        case '\\': c = '\\'; break;
        case '"': c = '"'; break;
        case 'u': {
          // \uXXXX — emit UTF-8; surrogate pairs are collapsed naively (rare here).
          if (i + 4 < len) {
            char hex[5] = {json[i + 1], json[i + 2], json[i + 3], json[i + 4], 0};
            uint32_t cp = (uint32_t)strtoul(hex, nullptr, 16);
            i += 4;
            if (cp < 0x80) {
              c = (char)cp;
            } else if (cp < 0x800) {
              if (o + 1 < outCap) { out[o++] = (char)(0xC0 | (cp >> 6)); out[o++] = (char)(0x80 | (cp & 0x3F)); }
              else *truncated = true;
              continue;
            } else {
              if (o + 2 < outCap) {
                out[o++] = (char)(0xE0 | (cp >> 12));
                out[o++] = (char)(0x80 | ((cp >> 6) & 0x3F));
                out[o++] = (char)(0x80 | (cp & 0x3F));
              } else *truncated = true;
              continue;
            }
          }
          break;
        }
        default: c = e; break;
      }
    }
    if (o + 1 < outCap) out[o++] = c;
    else *truncated = true;
  }
  if (outCap) out[o < outCap ? o : outCap - 1] = 0;
  return len;
}

bool jsonGetString(const char *json, size_t len, const char *key,
                   char *out, size_t outCap) {
  if (!out || outCap == 0) return false;
  out[0] = 0;
  size_t q;
  if (!findStringValue(json, len, key, &q)) return false;
  bool trunc = false;
  decodeString(json, len, q, out, outCap, &trunc);
  return !trunc;
}

static int b64val(char c) {
  if (c >= 'A' && c <= 'Z') return c - 'A';
  if (c >= 'a' && c <= 'z') return c - 'a' + 26;
  if (c >= '0' && c <= '9') return c - '0' + 52;
  if (c == '+' || c == '-') return 62;
  if (c == '/' || c == '_') return 63;
  return -1;
}

size_t base64Decode(const char *src, size_t srcLen, uint8_t *dst, size_t dstCap) {
  size_t o = 0;
  int quad[4], qn = 0;
  for (size_t i = 0; i < srcLen; i++) {
    char c = src[i];
    if (c == '=') break;
    int v = b64val(c);
    if (v < 0) continue; // skip whitespace/newlines
    quad[qn++] = v;
    if (qn == 4) {
      uint32_t n = ((uint32_t)quad[0] << 18) | ((uint32_t)quad[1] << 12) |
                   ((uint32_t)quad[2] << 6) | (uint32_t)quad[3];
      if (o < dstCap) dst[o++] = (uint8_t)(n >> 16);
      if (o < dstCap) dst[o++] = (uint8_t)(n >> 8);
      if (o < dstCap) dst[o++] = (uint8_t)n;
      qn = 0;
    }
  }
  if (qn >= 2) {
    uint32_t n = ((uint32_t)quad[0] << 18) | ((uint32_t)quad[1] << 12) |
                 (qn > 2 ? (uint32_t)quad[2] << 6 : 0);
    if (o < dstCap) dst[o++] = (uint8_t)(n >> 16);
    if (qn > 2 && o < dstCap) dst[o++] = (uint8_t)(n >> 8);
  }
  return o;
}

// Worst-case decoded size of a base64 string.
static size_t b64MaxDecoded(size_t srcLen) { return (srcLen / 4 + 1) * 3 + 3; }

uint8_t *jsonGetBase64(const char *json, size_t len, const char *key,
                       size_t *outLen) {
  if (outLen) *outLen = 0;
  size_t q;
  if (!findStringValue(json, len, key, &q)) return nullptr;
  // Find end of the string without decoding.
  size_t end = q + 1;
  while (end < len && json[end] != '"') {
    if (json[end] == '\\') end++;
    end++;
  }
  size_t srcLen = end - (q + 1);
  uint8_t *buf = (uint8_t *)malloc(b64MaxDecoded(srcLen));
  if (!buf) return nullptr;
  size_t n = base64Decode(json + q + 1, srcLen, buf, b64MaxDecoded(srcLen));
  if (outLen) *outLen = n;
  return buf;
}
