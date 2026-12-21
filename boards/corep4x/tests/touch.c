// Run from boards/corep4x with cc -std=c11 -Wall -Wextra -Werror tests/touch.c -o /tmp/test-touch && /tmp/test-touch
// Faults at the ESP-IDF panel IO boundary. No ESP-IDF or board needed.
#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <string.h>

typedef int esp_err_t;
typedef unsigned TickType_t;
typedef void *esp_lcd_panel_io_handle_t;
enum { ESP_OK, ESP_ERR_INVALID_RESPONSE, ESP_ERR_TIMEOUT, ESP_FAIL };
#define CST3XX_TOUCH_POINT_LIMIT 5
#define pdMS_TO_TICKS(ms) ((ms) / 10)
#define ESP_LOGW(tag, fmt, addr, phase, ...) ((void)(phase))

static unsigned ticks = 100;
static unsigned xTaskGetTickCount(void) { return ticks; }
static void vTaskDelay(unsigned delay) { ticks += delay; }

// S selects a report, R reads the first point, C reads the rest, A acknowledges.
// A failed receive dirties its buffer so a retry must overwrite those bytes.
static const char *script;
static unsigned failures;
static int fault;
static unsigned fingers;

static void expect(const char *ops, unsigned mask, int error)
{
    assert(!script || !*script);
    script = ops;
    failures = mask;
    fault = error;
}

static int transfer(char op)
{
    assert(*script == op);
    script++;
    int result = (failures & 1) ? fault : ESP_OK;
    failures >>= 1;
    return result;
}

static int esp_lcd_panel_io_tx_param(void *io, int cmd, const void *params, size_t len)
{
    assert(!io && cmd == 0xD0 && len == 3);
    const uint8_t *p = params;
    switch ((p[0] << 16) | (p[1] << 8) | p[2]) {
    case 0x070000: return transfer('S');
    case 0x0002AB: return transfer('A');
    case 0x000400: return transfer('W');
    case 0x000000: return transfer('M');
    case 0x000C00: return transfer('N');
    case 0x000100: return transfer('P');
    case 0x030000: return transfer('I');
    default: assert(false);
    }
}

static int esp_lcd_panel_io_rx_param(void *io, int cmd, void *buf, size_t len)
{
    assert(!io && !cmd);
    assert(len == 9 || len == 50 || len == 5);
    int err = transfer(len == 5 ? 'C' : 'R');
    memset(buf, err ? 0xFF : 0, len);
    if (!err && len == 9) ((uint8_t *)buf)[3] = fingers;
    return err;
}

#include "../components/m5stack_display/esp_lcd_touch_cst3xx/cst3xx_io.h"

int main(void)
{
    uint8_t data[50];
    expect("WWWMNP", 1, ESP_ERR_INVALID_RESPONSE);
    assert(cst3xx_configure(NULL) == ESP_OK);
    assert(ticks == 106);
    expect("WWMNN", 24, ESP_ERR_TIMEOUT);
    assert(cst3xx_configure(NULL) == ESP_ERR_TIMEOUT);
    expect("IRIR", 2, ESP_ERR_TIMEOUT);
    assert(cst3xx_transfer(NULL, 0xD0030000, data, sizeof(data)) == ESP_OK);

    fingers = 1;
    expect("SSRA", 1, ESP_ERR_INVALID_RESPONSE);
    assert(cst3xx_report(NULL, data) == ESP_OK && data[3] == 1);
    expect("SRSRA", 2, ESP_ERR_INVALID_RESPONSE);
    assert(cst3xx_report(NULL, data) == ESP_OK && data[3] == 1);
    expect("SRAA", 4, ESP_ERR_INVALID_RESPONSE);
    assert(cst3xx_report(NULL, data) == ESP_OK);
    expect("SRAA", 12, ESP_ERR_INVALID_RESPONSE);
    assert(cst3xx_report(NULL, data) == ESP_ERR_INVALID_RESPONSE);

    fingers = 2;
    expect("SRCSRCA", 4, ESP_ERR_INVALID_RESPONSE);
    assert(cst3xx_report(NULL, data) == ESP_OK && data[9] == 0);
    expect("SRCSRC", 36, ESP_ERR_INVALID_RESPONSE);
    assert(cst3xx_report(NULL, data) == ESP_ERR_INVALID_RESPONSE);
    expect("SR", 2, ESP_ERR_TIMEOUT);
    assert(cst3xx_report(NULL, data) == ESP_ERR_TIMEOUT);
    expect("S", 1, ESP_FAIL);
    assert(cst3xx_report(NULL, data) == ESP_FAIL);

    fingers = 0;
    expect("SRA", 0, ESP_OK);
    assert(cst3xx_report(NULL, data) == ESP_OK && data[3] == 0);
    assert(!*script);
}
