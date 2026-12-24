/*
 * FemtoChess's thin C interface to Espressif's USB host stack, for the firmware's Rust
 * (boards/corep4x/src/usb.rs): the e-boards on the CoreP4X's USB-A host port.
 *
 * - The USB host library on the high-speed controller (peripheral 0, its UTMI PHY), which drives
 *   the USB-A socket, installed and served by its own task as M5Stack's factory firmware does
 *   (github.com/m5stack/M5CoreP4X-UserDemo, components/m5_corep4_component: `usb_host_lib_task()`
 *   of m5_corep4_component.cpp, `usb_host_background_task()` of m5_corep4_usb.cpp).
 * - The CDC-ACM class driver and the CP210x, CH34x and FTDI chips' drivers (which open their
 *   devices through it): one serial link at a time, opened by the Rust side by its IDs, as ESP-IDF
 *   v6.1's CDC host example opens its devices (`example_cdc_open()`).
 * - The HID class driver: a HID interface of a device, taken the same way.
 *
 * What a device sends is copied, in the drivers' tasks, into a message buffer the Rust side reads;
 * the callbacks do nothing else. Every device attached is recorded (its descriptors, by the
 * CDC-ACM driver's new device callback) and logged, known or not.
 *
 * One link is open at a time, numbered: the drivers' callbacks carry its number and are ignored
 * once it is closed. All the calls on the link come from the thread that owns it (the e-board's
 * reader), under a lock nobody else takes; the callbacks only take the registry's lock, briefly,
 * never while a driver is called, and the receive buffer's writer lock.
 */
#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <string.h>

#include "esp_efuse.h"
#include "esp_efuse_table.h"
#include "esp_err.h"
#include "esp_intr_alloc.h"
#include "esp_log.h"
#include "freertos/FreeRTOS.h"
#include "freertos/message_buffer.h"
#include "freertos/semphr.h"
#include "freertos/task.h"
#include "usb/cdc_acm_host.h"
#include "usb/hid_host.h"
#include "usb/usb_host.h"
#include "usb/vcp_ch34x.h"
#include "usb/vcp_cp210x.h"
#include "usb/vcp_ftdi.h"

static const char *TAG = "femtochess_usb";

/* The transports: the values of `usb.rs`'s `transport` module. */
#define FC_USB_CDC_ACM 0
#define FC_USB_CP210X 1
#define FC_USB_CH34X 2
#define FC_USB_FTDI 3
#define FC_USB_HID 4

/* The factory firmware's USB host settings: level 1 interrupt, the high-speed controller. */
#define FC_USB_INTR_FLAGS ESP_INTR_FLAG_LEVEL1
#define FC_USB_PERIPHERAL_MAP (1U << 0)

/* The tasks: on the first core with the application; above it (5) and the e-board's reader (6),
 * the class drivers above the library's task as in ESP-IDF's CDC host example. */
#define FC_USB_CORE 0
#define FC_USB_STACK 4096
#define FC_USB_LIB_PRIORITY 10
#define FC_USB_DRIVER_PRIORITY 11

/* What is received and not read yet, chunk by chunk (a USB transfer or a HID report each). */
#define FC_USB_RX_BYTES 2048
/* The largest chunk read whole: a full-speed device's are 64 bytes. */
#define FC_USB_CHUNK 512
/* A serial link's largest write in one USB transfer (longer ones are split by the driver). */
#define FC_USB_OUT_BUFFER 64

#define FC_USB_MAX_DEVICES 8
#define FC_USB_MAX_HID 8

/* A device attached, as the Rust side reads it (`usb.rs`'s `ffi::Device`). */
typedef struct {
    uint8_t address;
    uint8_t speed; /* usb_speed_t: 0 low, 1 full, 2 high */
    uint16_t vid;
    uint16_t pid;
    uint16_t bcd_device;
    uint8_t device_class;
    uint8_t device_subclass;
    uint8_t device_protocol;
    uint8_t interfaces;
    uint16_t max_power_ma; /* what its configuration declares it draws from the bus */
    uint8_t self_powered;
    uint8_t configuration;
    char manufacturer[32];
    char product[32];
    char serial[24];
} fc_usb_device_t;

/* A serial line's settings (`usb.rs`'s `ffi::Line`). */
typedef struct {
    uint32_t baud;
    uint8_t data_bits;
    uint8_t parity;    /* CDC numbering: 0 none, 1 odd, 2 even */
    uint8_t stop_bits; /* CDC numbering: 0 one, 1 one and a half, 2 two */
    uint8_t dtr;
    uint8_t rts;
} fc_usb_line_t;

/* What opening a link did (`usb.rs`'s `ffi::Opened`). */
typedef struct {
    esp_err_t line_coding;      /* setting the line */
    esp_err_t control_lines;    /* setting DTR and RTS */
    esp_err_t line_coding_read; /* reading the line back */
    fc_usb_line_t line_read;
    uint8_t interface;          /* HID: the interface taken */
    uint8_t hid_subclass;
    uint8_t hid_protocol;
    uint16_t usage_page;        /* HID: its report descriptor's first usage page */
    uint16_t report_descriptor; /* HID: its report descriptor's length */
} fc_usb_opened_t;

/* A HID interface the HID driver announced, not taken yet. */
typedef struct {
    hid_host_device_handle_t handle;
    uint8_t address;
    uint8_t interface;
    uint8_t subclass;
    uint8_t protocol;
} fc_usb_hid_t;

/* ---- The registry of devices attached and HID interfaces announced ---- */

static SemaphoreHandle_t s_registry;
static fc_usb_device_t s_devices[FC_USB_MAX_DEVICES]; /* address 0: an empty slot */
static fc_usb_hid_t s_hid[FC_USB_MAX_HID];            /* handle NULL: an empty slot */

/* ---- The open link ---- */

static SemaphoreHandle_t s_link_lock; /* taken by the calls from the Rust side only */
static uint32_t s_link;               /* its number, 0 when none */
static uint32_t s_next = 1;
static int s_transport;
static cdc_acm_dev_hdl_t s_cdc;
static hid_host_device_handle_t s_hid_dev;

static _Atomic uint32_t s_current; /* the link the callbacks feed */
static _Atomic uint32_t s_gone;    /* the link whose device was unplugged */
static _Atomic uint32_t s_failed;  /* the link a transfer error stopped */
static _Atomic int s_failure;      /* that error: usb_transfer_status_t, or -1 */
static _Atomic uint32_t s_dropped; /* bytes the receive buffer had no room for */

static MessageBufferHandle_t s_rx;
static SemaphoreHandle_t s_rx_writer; /* one writer at a time (the CDC and HID tasks) */
static uint8_t s_scratch[FC_USB_CHUNK];

/* ---- Helpers ---- */

/* A string descriptor as ASCII (others as '?'), "" when there is none. */
static void ascii(const usb_str_desc_t *desc, char *out, size_t out_len)
{
    out[0] = '\0';
    if (desc == NULL || out_len == 0) {
        return;
    }
    size_t chars = desc->bLength >= 2 ? (desc->bLength - 2) / 2 : 0;
    size_t n = 0;
    for (size_t i = 0; i < chars && n + 1 < out_len; i++) {
        uint16_t c = desc->wData[i];
        out[n++] = (c >= 0x20 && c < 0x7F) ? (char)c : '?';
    }
    out[n] = '\0';
}

static const char *speed_name(uint8_t speed)
{
    switch (speed) {
    case USB_SPEED_LOW: return "low";
    case USB_SPEED_FULL: return "full";
    case USB_SPEED_HIGH: return "high";
    default: return "unknown";
    }
}

/* Copies what a link received into the receive buffer, if it is the link being fed. */
static void push(uint32_t link, const uint8_t *data, size_t len)
{
    if (len == 0 || link != atomic_load(&s_current)) {
        return;
    }
    xSemaphoreTake(s_rx_writer, portMAX_DELAY);
    if (link == atomic_load(&s_current) && xMessageBufferSend(s_rx, data, len, 0) != len) {
        atomic_fetch_add(&s_dropped, (uint32_t)len);
    }
    xSemaphoreGive(s_rx_writer);
}

/* Empties the receive buffer for a new link. */
static void reset_rx(uint32_t link)
{
    xSemaphoreTake(s_rx_writer, portMAX_DELAY);
    atomic_store(&s_current, link);
    xMessageBufferReset(s_rx);
    xSemaphoreGive(s_rx_writer);
}

/* A report descriptor's first usage page (a global item, tag 0), 0 when it has none. */
static uint16_t first_usage_page(const uint8_t *desc, size_t len)
{
    size_t i = 0;
    while (desc != NULL && i < len) {
        uint8_t prefix = desc[i];
        if (prefix == 0xFE) { /* a long item: its size, its tag, its data */
            if (i + 1 >= len) {
                break;
            }
            i += 3 + desc[i + 1];
            continue;
        }
        size_t size = (prefix & 3) == 3 ? 4 : (prefix & 3);
        if ((prefix & 0xFC) == 0x04 && size > 0 && i + size < len) {
            uint16_t page = desc[i + 1];
            if (size > 1) {
                page |= (uint16_t)desc[i + 2] << 8;
            }
            return page;
        }
        i += 1 + size;
    }
    return 0;
}

/* ---- The drivers' callbacks (in their tasks) ---- */

/* The CDC-ACM driver's: every device attached, the e-board or not. Records and logs it. */
static void on_new_device(usb_device_handle_t dev)
{
    const usb_device_desc_t *desc = NULL;
    usb_device_info_t info;
    if (usb_host_get_device_descriptor(dev, &desc) != ESP_OK || usb_host_device_info(dev, &info) != ESP_OK) {
        ESP_LOGW(TAG, "a device attached, its descriptors unread");
        return;
    }
    fc_usb_device_t d = {
        .address = info.dev_addr,
        .speed = (uint8_t)info.speed,
        .vid = desc->idVendor,
        .pid = desc->idProduct,
        .bcd_device = desc->bcdDevice,
        .device_class = desc->bDeviceClass,
        .device_subclass = desc->bDeviceSubClass,
        .device_protocol = desc->bDeviceProtocol,
        .configuration = info.bConfigurationValue,
    };
    const usb_config_desc_t *config = NULL;
    if (usb_host_get_active_config_descriptor(dev, &config) == ESP_OK && config != NULL) {
        d.interfaces = config->bNumInterfaces;
        d.max_power_ma = (uint16_t)config->bMaxPower * 2;
        d.self_powered = (config->bmAttributes & USB_BM_ATTRIBUTES_SELFPOWER) ? 1 : 0;
    }
    ascii(info.str_desc_manufacturer, d.manufacturer, sizeof(d.manufacturer));
    ascii(info.str_desc_product, d.product, sizeof(d.product));
    ascii(info.str_desc_serial_num, d.serial, sizeof(d.serial));
    ESP_LOGI(TAG,
             "attached: address %u, %s speed, %04x:%04x (device %x.%02x), class %02x/%02x/%02x, "
             "%u interface(s), %u mA%s, \"%s\" \"%s\", serial \"%s\"",
             d.address, speed_name(d.speed), d.vid, d.pid, d.bcd_device >> 8, d.bcd_device & 0xFF,
             d.device_class, d.device_subclass, d.device_protocol, d.interfaces, d.max_power_ma,
             d.self_powered ? " (self-powered)" : "", d.manufacturer, d.product, d.serial);

    xSemaphoreTake(s_registry, portMAX_DELAY);
    int slot = -1;
    for (int i = 0; i < FC_USB_MAX_DEVICES; i++) {
        if (s_devices[i].address == d.address) { /* an address given again: the old one left */
            slot = i;
            break;
        }
        if (slot < 0 && s_devices[i].address == 0) {
            slot = i;
        }
    }
    if (slot >= 0) {
        s_devices[slot] = d;
    }
    xSemaphoreGive(s_registry);
    if (slot < 0) {
        ESP_LOGW(TAG, "too many devices attached: address %u not recorded", d.address);
    }
}

/* The HID driver's: a HID interface of a device attached. Recorded until taken or gone. */
static void on_hid_interface(hid_host_device_handle_t handle, const hid_host_driver_event_t event, void *arg)
{
    (void)arg;
    if (event != HID_HOST_DRIVER_EVENT_CONNECTED) {
        return;
    }
    hid_host_dev_params_t params;
    if (hid_host_device_get_params(handle, &params) != ESP_OK) {
        return;
    }
    ESP_LOGI(TAG, "HID interface %u of address %u: subclass %u, protocol %u", params.iface_num, params.addr,
             params.sub_class, params.proto);
    bool recorded = false;
    xSemaphoreTake(s_registry, portMAX_DELAY);
    for (int i = 0; i < FC_USB_MAX_HID && !recorded; i++) {
        if (s_hid[i].handle == NULL) {
            s_hid[i] = (fc_usb_hid_t){
                .handle = handle,
                .address = params.addr,
                .interface = params.iface_num,
                .subclass = params.sub_class,
                .protocol = params.proto,
            };
            recorded = true;
        }
    }
    xSemaphoreGive(s_registry);
    if (!recorded) {
        ESP_LOGW(TAG, "too many HID interfaces: interface %u of address %u not recorded", params.iface_num,
                 params.addr);
    }
}

static bool on_serial_data(const uint8_t *data, size_t len, void *arg)
{
    push((uint32_t)(uintptr_t)arg, data, len);
    return true;
}

static void on_serial_event(const cdc_acm_host_dev_event_data_t *event, void *arg)
{
    uint32_t link = (uint32_t)(uintptr_t)arg;
    switch (event->type) {
    case CDC_ACM_HOST_DEVICE_DISCONNECTED:
        atomic_store(&s_gone, link);
        break;
    case CDC_ACM_HOST_ERROR:
        /* The driver stops reading after a transfer error: the link is done. */
        atomic_store(&s_failure, event->data.error);
        atomic_store(&s_failed, link);
        break;
    case CDC_ACM_HOST_SERIAL_STATE:
        ESP_LOGD(TAG, "serial state 0x%04x", event->data.serial_state.val);
        break;
    default:
        break;
    }
}

static void on_hid_event(hid_host_device_handle_t handle, const hid_host_interface_event_t event, void *arg)
{
    uint32_t link = (uint32_t)(uintptr_t)arg;
    static uint8_t report[FC_USB_CHUNK]; /* the HID driver's task only */
    switch (event) {
    case HID_HOST_INTERFACE_EVENT_INPUT_REPORT: {
        size_t len = 0;
        if (hid_host_device_get_raw_input_report_data(handle, report, sizeof(report), &len) == ESP_OK) {
            push(link, report, len);
        }
        break;
    }
    case HID_HOST_INTERFACE_EVENT_TRANSFER_ERROR:
        /* The driver stops reading after a transfer error: the link is done. */
        atomic_store(&s_failure, -1);
        atomic_store(&s_failed, link);
        break;
    case HID_HOST_INTERFACE_EVENT_DISCONNECTED:
        atomic_store(&s_gone, link);
        break;
    default:
        break;
    }
}

/* ---- The USB host library's task (the factory firmware's `usb_host_lib_task()`) ---- */

typedef struct {
    SemaphoreHandle_t done;
    esp_err_t result;
} fc_usb_init_t;

static void usb_host_task(void *arg)
{
    fc_usb_init_t *init = (fc_usb_init_t *)arg;
    usb_host_config_t config;
    memset(&config, 0, sizeof(config));
    config.intr_flags = FC_USB_INTR_FLAGS;
    config.peripheral_map = FC_USB_PERIPHERAL_MAP;
    esp_err_t err = usb_host_install(&config);
    init->result = err;
    xSemaphoreGive(init->done);
    if (err != ESP_OK) {
        vTaskDelete(NULL);
        return;
    }
    while (true) {
        uint32_t flags = 0;
        err = usb_host_lib_handle_events(pdMS_TO_TICKS(1000), &flags);
        if (err == ESP_ERR_TIMEOUT) {
            continue;
        }
        if (err != ESP_OK) {
            ESP_LOGE(TAG, "usb_host_lib_handle_events failed: %s", esp_err_to_name(err));
            vTaskDelay(pdMS_TO_TICKS(10));
            continue;
        }
        if (flags & USB_HOST_LIB_EVENT_FLAGS_NO_CLIENTS) {
            vTaskDelay(pdMS_TO_TICKS(10));
            continue;
        }
        if (flags & USB_HOST_LIB_EVENT_FLAGS_ALL_FREE) {
            err = usb_host_device_free_all();
            if (err != ESP_OK && err != ESP_ERR_NOT_FOUND) {
                ESP_LOGW(TAG, "usb_host_device_free_all returned %s", esp_err_to_name(err));
            }
        }
    }
}

/* ---- The Rust side's calls ---- */

/*
 * Starts the USB host: the library on the high-speed controller and its task, the CDC-ACM
 * driver, the HID driver. On a failure, `step` says where: 1 the locks and buffer, 2 the
 * library's task, 3 the library, 4 the CDC-ACM driver. The HID driver's own result is `hid`
 * (without it, HID boards are not seen; the rest works). Called once.
 */
esp_err_t fc_usb_start(int *step, esp_err_t *hid)
{
    *step = 1;
    *hid = ESP_ERR_INVALID_STATE;
    if (s_registry != NULL) {
        return ESP_ERR_INVALID_STATE;
    }
    s_registry = xSemaphoreCreateMutex();
    s_link_lock = xSemaphoreCreateMutex();
    s_rx_writer = xSemaphoreCreateMutex();
    s_rx = xMessageBufferCreate(FC_USB_RX_BYTES);
    if (s_registry == NULL || s_link_lock == NULL || s_rx_writer == NULL || s_rx == NULL) {
        return ESP_ERR_NO_MEM;
    }

    *step = 2;
    fc_usb_init_t init = {.done = xSemaphoreCreateBinary(), .result = ESP_FAIL};
    if (init.done == NULL) {
        return ESP_ERR_NO_MEM;
    }
    if (xTaskCreatePinnedToCore(usb_host_task, "usb_host", FC_USB_STACK, &init, FC_USB_LIB_PRIORITY, NULL,
                                FC_USB_CORE) != pdPASS) {
        vSemaphoreDelete(init.done);
        return ESP_ERR_NO_MEM;
    }
    /* The task gives the semaphore once `usb_host_install()` returned, whatever it returned. */
    xSemaphoreTake(init.done, portMAX_DELAY);
    vSemaphoreDelete(init.done);
    *step = 3;
    if (init.result != ESP_OK) {
        return init.result;
    }

    *step = 4;
    const cdc_acm_host_driver_config_t cdc = {
        .driver_task_stack_size = FC_USB_STACK,
        .driver_task_priority = FC_USB_DRIVER_PRIORITY,
        .xCoreID = FC_USB_CORE,
        .new_dev_cb = on_new_device,
    };
    esp_err_t err = cdc_acm_host_install(&cdc);
    if (err != ESP_OK) {
        return err;
    }

    const hid_host_driver_config_t hid_config = {
        .create_background_task = true,
        .task_priority = FC_USB_DRIVER_PRIORITY,
        .stack_size = FC_USB_STACK,
        .core_id = FC_USB_CORE,
        .callback = on_hid_interface,
        .callback_arg = NULL,
    };
    *hid = hid_host_install(&hid_config);
    *step = 0;
    return ESP_OK;
}

/* The eFuse USB_PHY_SEL, read only: which full-speed PHY USB-Serial-JTAG has (0: GPIO 24/25). */
int fc_usb_phy_sel(void)
{
    return esp_efuse_read_field_bit(ESP_EFUSE_USB_PHY_SEL) ? 1 : 0;
}

/*
 * The devices attached now (up to `max`), each once: those recorded at their attachment, less
 * those no longer enumerated (logged as detached). Returns how many were written.
 */
size_t fc_usb_devices(fc_usb_device_t *out, size_t max)
{
    uint8_t present[FC_USB_MAX_DEVICES * 2];
    int count = 0;
    if (s_registry == NULL || usb_host_device_addr_list_fill(sizeof(present), present, &count) != ESP_OK) {
        return 0;
    }
    size_t written = 0;
    xSemaphoreTake(s_registry, portMAX_DELAY);
    for (int i = 0; i < FC_USB_MAX_DEVICES; i++) {
        if (s_devices[i].address == 0) {
            continue;
        }
        bool here = false;
        for (int j = 0; j < count; j++) {
            here |= present[j] == s_devices[i].address;
        }
        if (!here) {
            ESP_LOGI(TAG, "detached: address %u, %04x:%04x", s_devices[i].address, s_devices[i].vid,
                     s_devices[i].pid);
            for (int h = 0; h < FC_USB_MAX_HID; h++) {
                if (s_hid[h].handle != NULL && s_hid[h].address == s_devices[i].address) {
                    s_hid[h].handle = NULL;
                }
            }
            s_devices[i].address = 0;
        } else if (written < max) {
            out[written++] = s_devices[i];
        }
    }
    xSemaphoreGive(s_registry);
    return written;
}

/*
 * Opens a serial link to the device `vid`:`pid` through `transport` (CDC-ACM or a chip's driver),
 * waiting at most `timeout_ms` (at least 1) for it, then sets its line and its modem lines and
 * reads its line back, each result in `opened`. The link's number is written to `link`.
 */
esp_err_t fc_usb_open_serial(int transport, uint16_t vid, uint16_t pid, uint32_t timeout_ms,
                             const fc_usb_line_t *line, fc_usb_opened_t *opened, uint32_t *link)
{
    if (s_link_lock == NULL) {
        return ESP_ERR_INVALID_STATE;
    }
    memset(opened, 0, sizeof(*opened));
    xSemaphoreTake(s_link_lock, portMAX_DELAY);
    if (s_link != 0) {
        xSemaphoreGive(s_link_lock);
        return ESP_ERR_INVALID_STATE;
    }
    uint32_t number = s_next++;
    reset_rx(number);
    const cdc_acm_host_device_config_t config = {
        .connection_timeout_ms = timeout_ms > 0 ? timeout_ms : 1, /* 0 would wait for ever */
        .out_buffer_size = FC_USB_OUT_BUFFER,
        .in_buffer_size = 0, /* the IN endpoint's packet size */
        .event_cb = on_serial_event,
        .data_cb = on_serial_data,
        .user_arg = (void *)(uintptr_t)number,
    };
    cdc_acm_dev_hdl_t handle = NULL;
    esp_err_t err;
    switch (transport) {
    case FC_USB_CDC_ACM:
        err = cdc_acm_host_open(vid, pid, 0, &config, &handle);
        break;
    case FC_USB_CP210X:
        err = vid == SILICON_LABS_VID ? cp210x_vcp_open(pid, 0, &config, &handle) : ESP_ERR_INVALID_ARG;
        break;
    case FC_USB_CH34X:
        err = vid == NANJING_QINHENG_MICROE_VID ? ch34x_vcp_open(pid, 0, &config, &handle) : ESP_ERR_INVALID_ARG;
        break;
    case FC_USB_FTDI:
        err = vid == FTDI_VID ? ftdi_vcp_open(pid, 0, &config, &handle) : ESP_ERR_INVALID_ARG;
        break;
    default:
        err = ESP_ERR_INVALID_ARG;
        break;
    }
    if (err != ESP_OK) {
        atomic_store(&s_current, 0);
        xSemaphoreGive(s_link_lock);
        return err;
    }

    cdc_acm_line_coding_t coding = {
        .dwDTERate = line->baud,
        .bCharFormat = line->stop_bits,
        .bParityType = line->parity,
        .bDataBits = line->data_bits,
    };
    opened->line_coding = cdc_acm_host_line_coding_set(handle, &coding);
    opened->control_lines = cdc_acm_host_set_control_line_state(handle, line->dtr != 0, line->rts != 0);
    cdc_acm_line_coding_t back = {0};
    opened->line_coding_read = cdc_acm_host_line_coding_get(handle, &back);
    opened->line_read = (fc_usb_line_t){
        .baud = back.dwDTERate,
        .data_bits = back.bDataBits,
        .parity = back.bParityType,
        .stop_bits = back.bCharFormat,
    };

    s_link = number;
    s_transport = transport;
    s_cdc = handle;
    *link = number;
    xSemaphoreGive(s_link_lock);
    return ESP_OK;
}

/* Closes a HID interface opened here: stopped and released, then taken off the driver's list. */
static void close_hid(hid_host_device_handle_t handle, uint32_t number)
{
    /* The first close calls back DISCONNECTED (unless the driver did it on an unplugging), the
     * second takes the interface off the driver's list. */
    if (atomic_load(&s_gone) != number) {
        hid_host_device_close(handle);
    }
    hid_host_device_close(handle);
}

/*
 * Opens a HID link to the device `vid`:`pid`: the first of its HID interfaces whose report
 * descriptor's first usage page is `usage_page` (any when 0), started. What was taken is in
 * `opened`, the link's number in `link`. ESP_ERR_NOT_FOUND: no such interface (yet).
 */
esp_err_t fc_usb_open_hid(uint16_t vid, uint16_t pid, uint16_t usage_page, fc_usb_opened_t *opened,
                          uint32_t *link, uint8_t *descriptor, size_t capacity)
{
    if (s_link_lock == NULL) {
        return ESP_ERR_INVALID_STATE;
    }
    memset(opened, 0, sizeof(*opened));
    xSemaphoreTake(s_link_lock, portMAX_DELAY);
    if (s_link != 0) {
        xSemaphoreGive(s_link_lock);
        return ESP_ERR_INVALID_STATE;
    }

    /* The device's address, then its interfaces announced. */
    fc_usb_hid_t candidates[FC_USB_MAX_HID];
    int found = 0;
    xSemaphoreTake(s_registry, portMAX_DELAY);
    for (int i = 0; i < FC_USB_MAX_DEVICES; i++) {
        if (s_devices[i].address == 0 || s_devices[i].vid != vid || s_devices[i].pid != pid) {
            continue;
        }
        for (int h = 0; h < FC_USB_MAX_HID; h++) {
            if (s_hid[h].handle != NULL && s_hid[h].address == s_devices[i].address) {
                candidates[found++] = s_hid[h];
            }
        }
        break;
    }
    xSemaphoreGive(s_registry);

    esp_err_t err = ESP_ERR_NOT_FOUND;
    for (int c = 0; c < found; c++) {
        fc_usb_hid_t *hid = &candidates[c];
        /* Taken or failed, it is no longer a candidate. */
        xSemaphoreTake(s_registry, portMAX_DELAY);
        for (int h = 0; h < FC_USB_MAX_HID; h++) {
            if (s_hid[h].handle == hid->handle) {
                s_hid[h].handle = NULL;
            }
        }
        xSemaphoreGive(s_registry);

        uint32_t number = s_next++;
        reset_rx(number);
        const hid_host_device_config_t config = {
            .callback = on_hid_event,
            .callback_arg = (void *)(uintptr_t)number,
        };
        err = hid_host_device_open(hid->handle, &config);
        if (err != ESP_OK) {
            atomic_store(&s_current, 0);
            continue;
        }
        size_t length = 0;
        const uint8_t *desc = hid_host_get_report_descriptor(hid->handle, &length);
        uint16_t page = desc != NULL ? first_usage_page(desc, length) : 0;
        if (usage_page != 0 && page != usage_page) {
            ESP_LOGI(TAG, "HID interface %u of address %u: usage page 0x%04x, not 0x%04x", hid->interface,
                     hid->address, page, usage_page);
            atomic_store(&s_current, 0);
            close_hid(hid->handle, number);
            err = ESP_ERR_NOT_FOUND;
            continue;
        }
        err = hid_host_device_start(hid->handle);
        if (err != ESP_OK) {
            atomic_store(&s_current, 0);
            close_hid(hid->handle, number);
            continue;
        }
        opened->interface = hid->interface;
        opened->hid_subclass = hid->subclass;
        opened->hid_protocol = hid->protocol;
        opened->usage_page = page;
        opened->report_descriptor = (uint16_t)length;
        if (desc != NULL && length <= capacity) {
            memcpy(descriptor, desc, length);
        }
        opened->line_coding = ESP_ERR_NOT_SUPPORTED;
        opened->control_lines = ESP_ERR_NOT_SUPPORTED;
        opened->line_coding_read = ESP_ERR_NOT_SUPPORTED;
        s_link = number;
        s_transport = FC_USB_HID;
        s_hid_dev = hid->handle;
        *link = number;
        xSemaphoreGive(s_link_lock);
        return ESP_OK;
    }
    xSemaphoreGive(s_link_lock);
    return err;
}

/* The state of `link`: ESP_ERR_NOT_FOUND unplugged, ESP_ERR_INVALID_RESPONSE stopped by a
 * transfer error, ESP_ERR_INVALID_STATE not the open link. */
static esp_err_t link_state(uint32_t link)
{
    if (link == 0 || link != atomic_load(&s_current)) {
        return ESP_ERR_INVALID_STATE;
    }
    if (atomic_load(&s_gone) == link) {
        return ESP_ERR_NOT_FOUND;
    }
    if (atomic_load(&s_failed) == link) {
        return ESP_ERR_INVALID_RESPONSE;
    }
    return ESP_OK;
}

/* FTDI boards share a USB ID but use different rates and DTR settings. */
esp_err_t fc_usb_ftdi_serial(uint32_t link, uint32_t baud, bool dtr)
{
    if (s_link_lock == NULL || link == 0) {
        return ESP_ERR_INVALID_ARG;
    }
    xSemaphoreTake(s_link_lock, portMAX_DELAY);
    esp_err_t err = link == s_link && s_transport == FC_USB_FTDI
                      ? link_state(link) : ESP_ERR_INVALID_STATE;
    if (err == ESP_OK) {
        cdc_acm_line_coding_t coding = { .dwDTERate = baud, .bDataBits = 8 };
        err = cdc_acm_host_line_coding_set(s_cdc, &coding);
        if (err == ESP_OK) {
            err = cdc_acm_host_set_control_line_state(s_cdc, dtr, true);
        }
    }
    xSemaphoreGive(s_link_lock);
    return err;
}

/*
 * Sends `data` on `link`: a serial link's bytes, waiting at most `timeout_ms`; or one HID output
 * report, as hidapi takes it: the first byte its report ID (0 when the device numbers none, then
 * not sent).
 */
esp_err_t fc_usb_write(uint32_t link, const uint8_t *data, size_t len, uint32_t timeout_ms)
{
    if (s_link_lock == NULL || len == 0) {
        return ESP_ERR_INVALID_ARG;
    }
    xSemaphoreTake(s_link_lock, portMAX_DELAY);
    esp_err_t err = link == s_link ? link_state(link) : ESP_ERR_INVALID_STATE;
    if (err == ESP_OK) {
        if (s_transport == FC_USB_HID) {
            uint8_t id = data[0];
            const uint8_t *report = id == 0 ? data + 1 : data;
            size_t length = id == 0 ? len - 1 : len;
            err = length > 0 ? hid_class_request_set_report(s_hid_dev, HID_REPORT_TYPE_OUTPUT, id,
                                                            (uint8_t *)report, length)
                             : ESP_ERR_INVALID_ARG;
        } else {
            err = cdc_acm_host_data_tx_blocking(s_cdc, data, len, timeout_ms);
        }
    }
    xSemaphoreGive(s_link_lock);
    return err;
}

/*
 * Reads what `link` received, one chunk (a USB transfer, a HID report) at most, waiting at most
 * `timeout_ms`; `read` is 0 when nothing came. A chunk longer than `len` is cut (the rest
 * counted as dropped).
 */
esp_err_t fc_usb_read(uint32_t link, uint8_t *buf, size_t len, uint32_t timeout_ms, size_t *read)
{
    *read = 0;
    esp_err_t err = link_state(link);
    if (err != ESP_OK) {
        return err;
    }
    size_t got = xMessageBufferReceive(s_rx, buf, len, pdMS_TO_TICKS(timeout_ms));
    if (got == 0) {
        size_t next = xMessageBufferNextLengthBytes(s_rx);
        if (next > len) {
            got = xMessageBufferReceive(s_rx, s_scratch, sizeof(s_scratch), 0);
            if (got > len) {
                atomic_fetch_add(&s_dropped, (uint32_t)(got - len));
                got = len;
            }
            memcpy(buf, s_scratch, got);
        }
    }
    *read = got;
    return ESP_OK;
}

/* Closes `link`, if it is the open one. */
void fc_usb_close(uint32_t link)
{
    if (s_link_lock == NULL) {
        return;
    }
    xSemaphoreTake(s_link_lock, portMAX_DELAY);
    if (link != 0 && link == s_link) {
        atomic_store(&s_current, 0);
        if (s_transport == FC_USB_HID) {
            close_hid(s_hid_dev, link);
            s_hid_dev = NULL;
        } else {
            esp_err_t err = cdc_acm_host_close(s_cdc);
            if (err != ESP_OK) {
                ESP_LOGW(TAG, "closing the serial device: %s", esp_err_to_name(err));
            }
            s_cdc = NULL;
        }
        s_link = 0;
    }
    xSemaphoreGive(s_link_lock);
}

/* The last transfer error (a usb_transfer_status_t, -1 for HID's) and the bytes dropped so far. */
void fc_usb_counters(int *failure, uint32_t *dropped)
{
    *failure = atomic_load(&s_failure);
    *dropped = atomic_load(&s_dropped);
}
