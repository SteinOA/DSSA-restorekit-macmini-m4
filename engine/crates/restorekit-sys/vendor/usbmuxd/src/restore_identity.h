#ifndef RK_RESTORE_IDENTITY_H
#define RK_RESTORE_IDENTITY_H
#include <stddef.h>
#include <stdint.h>
#include <string.h>

/* Pure descriptor parsing: no USB access, allocation, or locale-dependent rules. */
static const char *rk_string_shape(const unsigned char *data, size_t actual)
{
    if (!data || actual < 2 || actual > 255) return "short-or-oversized-descriptor";
    if (data[1] != 3) return "wrong-descriptor-type";
    if (data[0] != actual || (actual & 1)) return "invalid-descriptor-length";
    return NULL;
}

static const char *rk_advertised_language(const unsigned char *data, size_t actual, uint16_t *language)
{
    if (!language) return "missing-language-output";
    const char *error = rk_string_shape(data, actual);
    if (error) return error;
    if (actual < 4) return "empty-language-list";
    *language = 0;
    for (size_t i = 2; i < actual; i += 2) {
        uint16_t item = (uint16_t)(data[i] | ((uint16_t)data[i+1] << 8));
        if (!item) return "invalid-zero-language";
        if (!*language || item == 0x0409) *language = item;
    }
    return NULL;
}

static const char *rk_decode_restore_serial(const unsigned char *data, size_t actual, char *serial, size_t capacity)
{
    if (!serial || !capacity) return "missing-output-buffer";
    serial[0] = '\0';
    const char *error = rk_string_shape(data, actual);
    if (error) return error;
    size_t count = (actual - 2) / 2, decoded = 0;
    int padding = 0;
    for (size_t i = 0; i < count; i++) {
        unsigned char low = data[2 + i*2], high = data[3 + i*2];
        if (high || low > 0x7f) { serial[0] = '\0'; return "non-ascii-serial"; }
        /* Apple's fixed 40-code-unit restore descriptor zero-pads this 25-char
         * identity. Only a completely zero suffix is padding, never data. */
        if (!low) { padding = 1; continue; }
        if (padding) { serial[0] = '\0'; return "nonzero-after-serial-padding"; }
        if (decoded + 1 >= capacity) { serial[0] = '\0'; return "serial-too-long"; }
        serial[decoded++] = (char)low;
    }
    serial[decoded] = '\0';
    return NULL;
}

/* An expected identity is mandatory. Model/board/topology policy belongs to the
 * selected restore session, not this pure wire-format parser. */
static int rk_hex_digit(unsigned char ch)
{
    if (ch >= '0' && ch <= '9') return ch - '0';
    if (ch >= 'A' && ch <= 'F') return ch - 'A' + 10;
    if (ch >= 'a' && ch <= 'f') return ch - 'a' + 10;
    return -1;
}

static int rk_authorized_restore_serial(const char *serial, uint32_t expected_cpid, uint64_t expected_ecid)
{
    if (!serial || !expected_cpid || !expected_ecid) return 0;
    size_t length = strlen(serial), source = 0;
    uint32_t cpid = 0;
    uint64_t ecid = 0;
    if (length != 24 && length != 25) return 0;
    for (size_t i = 0; i < 24; i++) {
        if (i == 8 && length == 25) { if (serial[source++] != '-') return 0; }
        int digit = rk_hex_digit((unsigned char)serial[source++]);
        if (digit < 0) return 0;
        if (i < 8) cpid = (cpid << 4) | (uint32_t)digit;
        else ecid = (ecid << 4) | (uint64_t)digit;
    }
    return source == length && cpid == expected_cpid && ecid == expected_ecid;
}

static const char *rk_verify_restore_response(int completed, const unsigned char *data, size_t actual,
    char *serial, size_t capacity, uint32_t expected_cpid, uint64_t expected_ecid)
{
    if (!serial || !capacity) return "missing-output-buffer";
    serial[0] = '\0';
    if (!expected_cpid || !expected_ecid) return "missing-expected-identity";
    if (!completed) return "usb-transfer-not-completed";
    const char *error = rk_decode_restore_serial(data, actual, serial, capacity);
    if (error) return error;
    return rk_authorized_restore_serial(serial, expected_cpid, expected_ecid) ? NULL : "authorized-identity-mismatch";
}
#endif
