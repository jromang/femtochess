/*
 * FemtoChess's thin C interface to NimBLE, ESP-IDF's Bluetooth LE host, for the firmware's Rust
 * (boards/corep4x/src/ffi/ble.rs).
 *
 * The ESP32-P4 has no radio: the controller is the C6 module's (M5Stack's Stamp-AddOn C6, running
 * ESP-Hosted's firmware), reached through ESP-Hosted's HCI transport over the same SDIO link as
 * Wi-Fi (`CONFIG_ESP_HOSTED_ENABLE_BT_NIMBLE`, VHCI: ESP-Hosted's `host/drivers/bt/vhci_drv.c` is
 * NimBLE's transport to the controller). The order is that of ESP-Hosted's own example for this
 * case (`examples/host_nimble_bleprph_host_only_vhci`, Apache-2.0): the link up
 * (`esp_hosted_connect_to_slave()`, src/hosted.rs), the module's controller initialised and enabled
 * by ESP-Hosted's requests, then NimBLE's port, its services, its host task, and its sync with the
 * controller.
 *
 * - The peripheral, the Pegasus emulation: one service with a characteristic the phone writes and
 *   one we notify (the Nordic UART service; its UUIDs and the name come from the Rust side,
 *   `femtochess_eboard_proto::pegasus`), advertised while no phone is connected: the flags and the
 *   service's UUID in the advertisement, the name in the scan response (both do not fit in one).
 * - The central, the e-boards over Bluetooth LE (Chessnut's): a board found by its name in a scan,
 *   connected, its characteristics found, its notifications subscribed to; then written and read as
 *   the e-board's link. Both roles run at once (NimBLE and the C6's controller are multi-role).
 *
 * NimBLE's callbacks run in its host task and do little: they copy what came into a message buffer
 * the Rust side reads, set a bit the Rust side waits for, or start the next step of a procedure.
 * Each side's message buffer has one writer (the host task) and one reader (the thread that reads
 * it: the application's for the phone, the e-board's reader for the board).
 */
#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#include "esp_err.h"
#include "esp_hosted.h"
#include "esp_log.h"
#include "freertos/FreeRTOS.h"
#include "freertos/event_groups.h"
#include "freertos/message_buffer.h"
#include "freertos/semphr.h"
#include "freertos/task.h"
#include "host/ble_hs.h"
#include "host/ble_uuid.h"
#include "host/util/util.h"
#include "nimble/hci_common.h"
#include "nimble/nimble_port.h"
#include "nimble/nimble_port_freertos.h"
#include "services/gap/ble_svc_gap.h"
#include "services/gatt/ble_svc_gatt.h"

static const char *TAG = "femtochess_ble";

/* NimBLE's way to send an HCI command and wait for its answer, declared in its private
 * `host/src/ble_hs_hci_priv.h`: used once, for the controller's version. */
int ble_hs_hci_cmd_tx(uint16_t opcode, const void *cmd, uint8_t cmd_len, void *rsp, uint8_t rsp_len);

/* What each side's message buffer holds, and its largest message (ATT's largest value, 512). */
#define FC_BLE_BUFFER 2048
#define FC_BLE_MESSAGE 512

/* The phone's events (`ble.rs`'s `uart`), each message's first byte. */
#define FC_BLE_UART_CONNECTED 1
#define FC_BLE_UART_DISCONNECTED 2
#define FC_BLE_UART_RECEIVED 3

/* Advertising every 100 to 150 ms: found within a second, the radio left to Wi-Fi meanwhile. */
#define FC_BLE_ADV_MIN BLE_GAP_ADV_ITVL_MS(100)
#define FC_BLE_ADV_MAX BLE_GAP_ADV_ITVL_MS(150)

/* Looking for a board: 50 ms every 100 ms, an active scan (a name may be in a scan response). */
#define FC_BLE_SCAN_INTERVAL BLE_GAP_SCAN_ITVL_MS(100)
#define FC_BLE_SCAN_WINDOW BLE_GAP_SCAN_WIN_MS(50)

/* How long NimBLE tries to connect to a board before giving up. */
#define FC_BLE_CONNECT_MS 8000

/* A notification that finds no buffer is tried again every 10 ms, 50 times at most. */
#define FC_BLE_NOTIFY_RETRY_MS 10
#define FC_BLE_NOTIFY_TRIES 50

/* The board's procedures, the bits the Rust side waits for. */
#define FC_BLE_FOUND BIT0
#define FC_BLE_SCANNED BIT1
#define FC_BLE_READY BIT2
#define FC_BLE_FAILED BIT3
#define FC_BLE_WRITTEN BIT4
#define FC_BLE_CLOSED BIT5

/* Where a board's set-up stopped (`ble.rs`'s `board_step`). */
#define FC_BLE_STEP_UUIDS 1
#define FC_BLE_STEP_CONNECT 2
#define FC_BLE_STEP_MTU 3
#define FC_BLE_STEP_DISCOVER 4
#define FC_BLE_STEP_CHARACTERISTICS 5
#define FC_BLE_STEP_SUBSCRIBE 6
#define FC_BLE_STEP_SUBSCRIBE_REPLIES 7
#define FC_BLE_STEP_READY 8

#define FC_BLE_NONE BLE_HS_CONN_HANDLE_NONE

/* What the Rust side reads of the controller (`ffi/ble.rs`'s `Info`). */
typedef struct {
    uint8_t address[6]; /* the most significant byte first */
    uint8_t address_type; /* 0 public, 1 random */
    uint8_t hci_version;
    uint16_t hci_revision;
    uint8_t lmp_version;
    uint16_t manufacturer;
    uint16_t lmp_subversion;
    uint16_t preferred_mtu;
} fc_ble_info_t;

/* ---- The stack ---- */

static SemaphoreHandle_t s_sync; /* given at each sync with the controller */
static _Atomic bool s_synced;
static _Atomic int s_resets;
static _Atomic int s_reset_reason;
static uint8_t s_own_addr_type;
static bool s_started;
static _Atomic uint32_t s_dropped;      /* bytes that found no room in a message buffer */
static uint8_t s_message[FC_BLE_MESSAGE + 1]; /* the host task's message being built */

/* ---- The peripheral: the Pegasus emulation ---- */

static ble_uuid_any_t s_uart_service;
static ble_uuid_any_t s_uart_rx;
static ble_uuid_any_t s_uart_tx;
static uint16_t s_uart_tx_handle;
static char s_name[32];
static MessageBufferHandle_t s_uart_events;
static _Atomic bool s_advertise;
static _Atomic uint16_t s_uart_conn = FC_BLE_NONE;
static _Atomic bool s_uart_subscribed;

/* ---- The central: an e-board ---- */

static MessageBufferHandle_t s_board_data_in;
static EventGroupHandle_t s_board_bits;
static _Atomic uint32_t s_board_attempt; /* the procedure the callbacks serve */
static _Atomic uint32_t s_board_write_id;
static char s_board_name_part[24];
static ble_addr_t s_found_address;
static int8_t s_found_rssi;
static char s_found_name[32];
static ble_uuid_any_t s_board_data_uuid;
static ble_uuid_any_t s_board_write_uuid;
static ble_uuid_any_t s_board_replies_uuid;
static bool s_board_has_replies;
static _Atomic uint16_t s_board_conn = FC_BLE_NONE;
static _Atomic bool s_board_up;
static uint16_t s_board_data;    /* value handles, 0 until found */
static uint16_t s_board_write;
static uint16_t s_board_replies;
static uint8_t s_board_write_properties;
static uint16_t s_board_mtu;
static int s_board_step;
static int s_board_status;
static _Atomic int s_board_write_status;
static _Atomic int s_board_reason; /* the last disconnection's reason */
static uint8_t s_board_read[FC_BLE_MESSAGE]; /* the reader's: a message longer than its buffer */

static int uart_gap_event(struct ble_gap_event *event, void *arg);

/* Writes `len` bytes as one message, or counts them dropped. Host task only. */
static void push(MessageBufferHandle_t buffer, const uint8_t *data, size_t len)
{
    if (buffer == NULL || xMessageBufferSend(buffer, data, len, 0) != len) {
        atomic_fetch_add(&s_dropped, (uint32_t)len);
    }
}

/* Copies an mbuf (a write, a notification) into `s_message` after `header` bytes, at most
 * FC_BLE_MESSAGE bytes; its length. Host task only. */
static size_t take(const struct os_mbuf *om, size_t header)
{
    uint16_t len = OS_MBUF_PKTLEN(om);
    if (len > FC_BLE_MESSAGE) {
        atomic_fetch_add(&s_dropped, (uint32_t)(len - FC_BLE_MESSAGE));
        len = FC_BLE_MESSAGE;
    }
    uint16_t copied = 0;
    int rc = ble_hs_mbuf_to_flat(om, &s_message[header], len, &copied);
    if (rc != 0 && rc != BLE_HS_EMSGSIZE) {
        return 0;
    }
    return copied;
}

/* A peer's address, most significant byte first. */
static void log_connection(const char *who, uint16_t conn)
{
    struct ble_gap_conn_desc desc;
    if (ble_gap_conn_find(conn, &desc) != 0) {
        ESP_LOGI(TAG, "%s (connection %u)", who, conn);
        return;
    }
    const uint8_t *a = desc.peer_ota_addr.val;
    ESP_LOGI(TAG, "%s: %02x:%02x:%02x:%02x:%02x:%02x (%s), interval %u.%02u ms, latency %u, timeout %u ms",
             who, a[5], a[4], a[3], a[2], a[1], a[0],
             desc.peer_ota_addr.type == BLE_ADDR_PUBLIC ? "public" : "random",
             desc.conn_itvl * 125 / 100, desc.conn_itvl * 125 % 100, desc.conn_latency,
             desc.supervision_timeout * 10);
}

/* ---- The peripheral ---- */

static int uart_access(uint16_t conn, uint16_t attr, struct ble_gatt_access_ctxt *ctxt, void *arg)
{
    (void)conn;
    (void)attr;
    (void)arg;
    if (ctxt->op != BLE_GATT_ACCESS_OP_WRITE_CHR) {
        return BLE_ATT_ERR_UNLIKELY;
    }
    s_message[0] = FC_BLE_UART_RECEIVED;
    size_t len = take(ctxt->om, 1);
    push(s_uart_events, s_message, 1 + len);
    return 0;
}

/* The Nordic UART service: the phone writes `s_uart_rx` and subscribes to `s_uart_tx`. */
static const struct ble_gatt_svc_def s_services[] = {
    {
        .type = BLE_GATT_SVC_TYPE_PRIMARY,
        .uuid = &s_uart_service.u,
        .characteristics =
            (struct ble_gatt_chr_def[]){
                {
                    .uuid = &s_uart_rx.u,
                    .access_cb = uart_access,
                    .flags = BLE_GATT_CHR_F_WRITE | BLE_GATT_CHR_F_WRITE_NO_RSP,
                },
                {
                    .uuid = &s_uart_tx.u,
                    .access_cb = uart_access,
                    .flags = BLE_GATT_CHR_F_NOTIFY,
                    .val_handle = &s_uart_tx_handle,
                },
                {0},
            },
    },
    {0},
};

static void uart_event(uint8_t kind)
{
    push(s_uart_events, &kind, 1);
}

/* Advertises the service, if the Rust side asked, NimBLE is in sync and no phone is connected. */
static int advertise(void)
{
    if (!atomic_load(&s_advertise) || !atomic_load(&s_synced) ||
        atomic_load(&s_uart_conn) != FC_BLE_NONE || ble_gap_adv_active()) {
        return 0;
    }
    struct ble_hs_adv_fields fields;
    memset(&fields, 0, sizeof(fields));
    fields.flags = BLE_HS_ADV_F_DISC_GEN | BLE_HS_ADV_F_BREDR_UNSUP;
    fields.uuids128 = &s_uart_service.u128;
    fields.num_uuids128 = 1;
    fields.uuids128_is_complete = 1;
    int rc = ble_gap_adv_set_fields(&fields);
    if (rc == 0) {
        struct ble_hs_adv_fields response;
        memset(&response, 0, sizeof(response));
        response.name = (const uint8_t *)s_name;
        response.name_len = (uint8_t)strlen(s_name);
        response.name_is_complete = 1;
        rc = ble_gap_adv_rsp_set_fields(&response);
    }
    if (rc == 0) {
        struct ble_gap_adv_params params;
        memset(&params, 0, sizeof(params));
        params.conn_mode = BLE_GAP_CONN_MODE_UND;
        params.disc_mode = BLE_GAP_DISC_MODE_GEN;
        params.itvl_min = FC_BLE_ADV_MIN;
        params.itvl_max = FC_BLE_ADV_MAX;
        rc = ble_gap_adv_start(s_own_addr_type, NULL, BLE_HS_FOREVER, &params, uart_gap_event, NULL);
    }
    if (rc != 0 && rc != BLE_HS_EALREADY) {
        ESP_LOGW(TAG, "advertising: NimBLE error %d", rc);
    }
    return rc;
}

/* The phone's connection's events (NimBLE's host task). */
static int uart_gap_event(struct ble_gap_event *event, void *arg)
{
    (void)arg;
    switch (event->type) {
    case BLE_GAP_EVENT_CONNECT:
        if (event->connect.status == 0) {
            atomic_store(&s_uart_conn, event->connect.conn_handle);
            log_connection("a phone connected", event->connect.conn_handle);
        } else {
            ESP_LOGW(TAG, "a phone's connection failed (status %d)", event->connect.status);
            advertise();
        }
        break;
    case BLE_GAP_EVENT_DISCONNECT:
        if (event->disconnect.conn.conn_handle == atomic_load(&s_uart_conn)) {
            ESP_LOGI(TAG, "the phone disconnected (reason 0x%x)", event->disconnect.reason);
            atomic_store(&s_uart_conn, FC_BLE_NONE);
            if (atomic_exchange(&s_uart_subscribed, false)) {
                uart_event(FC_BLE_UART_DISCONNECTED);
            }
            advertise();
        }
        break;
    case BLE_GAP_EVENT_SUBSCRIBE:
        if (event->subscribe.attr_handle == s_uart_tx_handle) {
            bool on = event->subscribe.cur_notify;
            ESP_LOGI(TAG, "the phone %s the notifications", on ? "subscribed to" : "unsubscribed from");
            if (atomic_exchange(&s_uart_subscribed, on) != on) {
                uart_event(on ? FC_BLE_UART_CONNECTED : FC_BLE_UART_DISCONNECTED);
            }
        }
        break;
    case BLE_GAP_EVENT_MTU:
        ESP_LOGI(TAG, "the phone's MTU: %u", event->mtu.value);
        break;
    case BLE_GAP_EVENT_ENC_CHANGE:
        ESP_LOGI(TAG, "the phone's link encrypted: status %d", event->enc_change.status);
        break;
    case BLE_GAP_EVENT_ADV_COMPLETE:
        advertise();
        break;
    default:
        break;
    }
    return 0;
}

/* ---- The stack ---- */

static void on_sync(void)
{
    int rc = ble_hs_util_ensure_addr(0);
    if (rc == 0) {
        rc = ble_hs_id_infer_auto(0, &s_own_addr_type);
    }
    if (rc != 0) {
        ESP_LOGE(TAG, "no address of our own (NimBLE error %d)", rc);
    }
    bool again = atomic_load(&s_resets) > 0;
    atomic_store(&s_synced, true);
    if (again) {
        ESP_LOGI(TAG, "in sync with the controller again");
    }
    xSemaphoreGive(s_sync);
    advertise();
}

/* NimBLE lost the controller (or never reached it: it tries again every 2 s or so). */
static void on_reset(int reason)
{
    bool was = atomic_exchange(&s_synced, false);
    int resets = atomic_fetch_add(&s_resets, 1);
    atomic_store(&s_reset_reason, reason);
    if (was || resets == 0) {
        ESP_LOGW(TAG, "NimBLE reset (reason %d%s)", reason,
                 reason == BLE_HS_ETIMEOUT_HCI ? ": the controller did not answer" : "");
    }
}

static void host_task(void *param)
{
    (void)param;
    nimble_port_run();
    nimble_port_freertos_deinit();
}

/* Parses a 128-bit UUID's text ("6e400001-b5a3-…"). */
static bool parse_uuid(ble_uuid_any_t *uuid, const char *text)
{
    return text != NULL && ble_uuid_from_str(uuid, text) == 0 && uuid->u.type == BLE_UUID_TYPE_128;
}

/*
 * The module's Bluetooth controller, initialised then enabled by ESP-Hosted's requests (the
 * controller is off at the module's start since ESP-Hosted 2.5.2). `step` gets 1 for the
 * initialisation, 2 for the enabling: a module's firmware without Bluetooth fails the first.
 */
esp_err_t fc_ble_controller_start(int *step)
{
    *step = 1;
    esp_err_t err = esp_hosted_bt_controller_init();
    if (err != ESP_OK) {
        return err;
    }
    *step = 2;
    return esp_hosted_bt_controller_enable();
}

/*
 * NimBLE's host: its port and transport, the Pegasus's service (`service`, its characteristics
 * `rx` and `tx`), the security manager (no input nor output, no bonding: nothing to pair), the
 * device's `name`, the host's task; then waits up to `sync_ms` for its sync with the controller.
 * `step` gets where it stopped: 1 the buffers, 2 NimBLE's port, 3 the UUIDs, 4 the services, 5 the
 * name, 6 the sync; `resets` and `reason` NimBLE's resets meanwhile and the last one's reason.
 * Without the sync, NimBLE stays up and keeps trying.
 */
esp_err_t fc_ble_host_start(const char *name, const char *service, const char *rx, const char *tx,
                            uint32_t sync_ms, int *step, int *resets, int *reason)
{
    *resets = 0;
    *reason = 0;
    if (s_started) {
        return ESP_ERR_INVALID_STATE;
    }
    *step = 1;
    s_sync = xSemaphoreCreateBinary();
    s_uart_events = xMessageBufferCreate(FC_BLE_BUFFER);
    s_board_data_in = xMessageBufferCreate(FC_BLE_BUFFER);
    s_board_bits = xEventGroupCreate();
    if (s_sync == NULL || s_uart_events == NULL || s_board_data_in == NULL || s_board_bits == NULL) {
        return ESP_ERR_NO_MEM;
    }
    *step = 2;
    esp_err_t err = nimble_port_init();
    if (err != ESP_OK) {
        return err;
    }
    s_started = true;
    *step = 3;
    if (!parse_uuid(&s_uart_service, service) || !parse_uuid(&s_uart_rx, rx) ||
        !parse_uuid(&s_uart_tx, tx)) {
        return ESP_ERR_INVALID_ARG;
    }
    *step = 4;
    ble_hs_cfg.sync_cb = on_sync;
    ble_hs_cfg.reset_cb = on_reset;
    ble_hs_cfg.sm_io_cap = BLE_SM_IO_CAP_NO_IO;
    ble_hs_cfg.sm_bonding = 0;
    ble_hs_cfg.sm_mitm = 0;
    ble_hs_cfg.sm_sc = 1;
    ble_svc_gap_init();
    ble_svc_gatt_init();
    int rc = ble_gatts_count_cfg(s_services);
    if (rc == 0) {
        rc = ble_gatts_add_svcs(s_services);
    }
    if (rc != 0) {
        ESP_LOGE(TAG, "the service: NimBLE error %d", rc);
        return ESP_FAIL;
    }
    *step = 5;
    snprintf(s_name, sizeof(s_name), "%s", name);
    if (ble_svc_gap_device_name_set(s_name) != 0) {
        return ESP_ERR_INVALID_ARG;
    }
    *step = 6;
    nimble_port_freertos_init(host_task);
    bool synced = xSemaphoreTake(s_sync, pdMS_TO_TICKS(sync_ms)) == pdTRUE;
    *resets = atomic_load(&s_resets);
    *reason = atomic_load(&s_reset_reason);
    return synced ? ESP_OK : ESP_ERR_TIMEOUT;
}

/* The controller: our address, its Bluetooth version and maker (its answer to HCI's Read Local
 * Version Information), and NimBLE's preferred MTU. */
esp_err_t fc_ble_info(fc_ble_info_t *info)
{
    memset(info, 0, sizeof(*info));
    if (!atomic_load(&s_synced)) {
        return ESP_ERR_INVALID_STATE;
    }
    uint8_t address[6];
    uint8_t type = s_own_addr_type == BLE_OWN_ADDR_PUBLIC ? BLE_ADDR_PUBLIC : BLE_ADDR_RANDOM;
    if (ble_hs_id_copy_addr(type, address, NULL) == 0) {
        for (int i = 0; i < 6; i++) {
            info->address[i] = address[5 - i];
        }
    }
    info->address_type = type;
    info->preferred_mtu = ble_att_preferred_mtu();
    struct ble_hci_ip_rd_local_ver_rp version;
    int rc = ble_hs_hci_cmd_tx(BLE_HCI_OP(BLE_HCI_OGF_INFO_PARAMS, BLE_HCI_OCF_IP_RD_LOCAL_VER), NULL, 0,
                               &version, sizeof(version));
    if (rc != 0) {
        ESP_LOGW(TAG, "the controller's version: NimBLE error %d", rc);
        return ESP_FAIL;
    }
    info->hci_version = version.hci_ver;
    info->hci_revision = version.hci_rev;
    info->lmp_version = version.lmp_ver;
    info->manufacturer = version.manufacturer;
    info->lmp_subversion = version.lmp_subver;
    return ESP_OK;
}

/* Bytes that found no room in a message buffer since the start. */
uint32_t fc_ble_dropped(void)
{
    return atomic_load(&s_dropped);
}

/* ---- The peripheral, for the Rust side ---- */

/* Advertises from now on, whenever no phone is connected; `rc` gets NimBLE's error. */
esp_err_t fc_ble_uart_advertise(int *rc)
{
    atomic_store(&s_advertise, true);
    *rc = advertise();
    return *rc == 0 || *rc == BLE_HS_EALREADY ? ESP_OK : ESP_FAIL;
}

/* The phone's next event, without waiting: its length (0: none), its first byte its kind, the
 * rest what was written. `buf` holds FC_BLE_MESSAGE + 1 bytes. */
size_t fc_ble_uart_poll(uint8_t *buf, size_t cap)
{
    if (s_uart_events == NULL || cap < FC_BLE_MESSAGE + 1) {
        return 0;
    }
    return xMessageBufferReceive(s_uart_events, buf, cap, 0);
}

/* Sends one notification, waiting for a buffer if NimBLE has none. */
static int notify_one(uint16_t conn, const uint8_t *data, size_t len)
{
    for (int tries = 0;; tries++) {
        struct os_mbuf *om = ble_hs_mbuf_from_flat(data, (uint16_t)len);
        /* The mbuf is NimBLE's once given, sent or not. */
        int rc = om == NULL ? BLE_HS_ENOMEM : ble_gatts_notify_custom(conn, s_uart_tx_handle, om);
        if (rc != BLE_HS_ENOMEM || tries >= FC_BLE_NOTIFY_TRIES) {
            return rc;
        }
        vTaskDelay(pdMS_TO_TICKS(FC_BLE_NOTIFY_RETRY_MS) + 1);
    }
}

/* Sends `data` to the subscribed phone in notifications of the connection's MTU less 3; `mtu`
 * gets the MTU, `rc` NimBLE's error. */
esp_err_t fc_ble_uart_notify(const uint8_t *data, size_t len, uint16_t *mtu, int *rc)
{
    *rc = 0;
    uint16_t conn = atomic_load(&s_uart_conn);
    if (conn == FC_BLE_NONE || !atomic_load(&s_uart_subscribed)) {
        return ESP_ERR_INVALID_STATE;
    }
    *mtu = ble_att_mtu(conn);
    size_t chunk = *mtu > 23 ? *mtu - 3 : 20;
    for (size_t at = 0; at < len; at += chunk) {
        size_t n = len - at < chunk ? len - at : chunk;
        *rc = notify_one(conn, data + at, n);
        if (*rc != 0) {
            return *rc == BLE_HS_ENOTCONN ? ESP_ERR_INVALID_STATE : ESP_FAIL;
        }
    }
    return ESP_OK;
}

/* ---- The central ---- */

static bool current(void *arg)
{
    return (uint32_t)(uintptr_t)arg == atomic_load(&s_board_attempt);
}

/* Whether `name` (not zero-ended) holds `part`. */
static bool name_holds(const uint8_t *name, size_t len, const char *part)
{
    size_t n = strlen(part);
    for (size_t i = 0; n > 0 && i + n <= len; i++) {
        if (memcmp(name + i, part, n) == 0) {
            return true;
        }
    }
    return false;
}

static int board_scan_event(struct ble_gap_event *event, void *arg)
{
    if (!current(arg)) {
        return 0;
    }
    if (event->type == BLE_GAP_EVENT_DISC) {
        struct ble_hs_adv_fields fields;
        if (ble_hs_adv_parse_fields(&fields, event->disc.data, event->disc.length_data) != 0 ||
            fields.name == NULL || !name_holds(fields.name, fields.name_len, s_board_name_part) ||
            (xEventGroupGetBits(s_board_bits) & FC_BLE_FOUND)) {
            return 0;
        }
        s_found_address = event->disc.addr;
        s_found_rssi = event->disc.rssi;
        size_t n = fields.name_len < sizeof(s_found_name) - 1 ? fields.name_len : sizeof(s_found_name) - 1;
        memcpy(s_found_name, fields.name, n);
        s_found_name[n] = 0;
        ble_gap_disc_cancel();
        xEventGroupSetBits(s_board_bits, FC_BLE_FOUND);
    } else if (event->type == BLE_GAP_EVENT_DISC_COMPLETE) {
        xEventGroupSetBits(s_board_bits, FC_BLE_SCANNED);
    }
    return 0;
}

/* The board's set-up failed at `step` with `status` (NimBLE's or the board's ATT error). */
static void board_failed(int step, int status)
{
    s_board_step = step;
    s_board_status = status;
    uint16_t conn = atomic_load(&s_board_conn);
    if (conn != FC_BLE_NONE) {
        ble_gap_terminate(conn, BLE_ERR_REM_USER_CONN_TERM);
    }
    xEventGroupSetBits(s_board_bits, FC_BLE_FAILED);
}

static void board_ready(void)
{
    s_board_step = FC_BLE_STEP_READY;
    atomic_store(&s_board_up, true);
    xEventGroupSetBits(s_board_bits, FC_BLE_READY);
}

static int board_subscribed(uint16_t conn, const struct ble_gatt_error *error, struct ble_gatt_attr *attr,
                            void *arg);

/* Turns a characteristic's notifications on: its client characteristic configuration right after
 * its value, as PicoChess writes it (`eboard/ble_transport.py`, `_init_characteristics`: the
 * value's handle + 1). */
static void board_subscribe(uint16_t conn, uint16_t value, void *arg)
{
    static const uint8_t on[2] = {1, 0};
    s_board_step = value == s_board_data ? FC_BLE_STEP_SUBSCRIBE : FC_BLE_STEP_SUBSCRIBE_REPLIES;
    int rc = ble_gattc_write_flat(conn, value + 1, on, sizeof(on), board_subscribed, arg);
    if (rc == 0) {
        return;
    }
    if (s_board_step == FC_BLE_STEP_SUBSCRIBE) {
        board_failed(FC_BLE_STEP_SUBSCRIBE, rc);
    } else {
        ESP_LOGW(TAG, "the board's replies: no notifications (NimBLE error %d)", rc);
        board_ready();
    }
}

static int board_subscribed(uint16_t conn, const struct ble_gatt_error *error, struct ble_gatt_attr *attr,
                            void *arg)
{
    (void)attr;
    if (!current(arg)) {
        return 0;
    }
    if (s_board_step == FC_BLE_STEP_SUBSCRIBE) {
        if (error->status != 0) {
            board_failed(FC_BLE_STEP_SUBSCRIBE, error->status);
            return 0;
        }
        if (s_board_replies != 0) {
            board_subscribe(conn, s_board_replies, arg);
            return 0;
        }
    } else if (error->status != 0) {
        ESP_LOGW(TAG, "the board's replies: no notifications (status 0x%x)", error->status);
    }
    board_ready();
    return 0;
}

static int board_characteristic(uint16_t conn, const struct ble_gatt_error *error,
                                const struct ble_gatt_chr *chr, void *arg)
{
    if (!current(arg)) {
        return 0;
    }
    if (error->status == 0 && chr != NULL) {
        if (ble_uuid_cmp(&chr->uuid.u, &s_board_data_uuid.u) == 0) {
            s_board_data = chr->val_handle;
        } else if (ble_uuid_cmp(&chr->uuid.u, &s_board_write_uuid.u) == 0) {
            s_board_write = chr->val_handle;
            s_board_write_properties = chr->properties;
        } else if (s_board_has_replies && ble_uuid_cmp(&chr->uuid.u, &s_board_replies_uuid.u) == 0) {
            s_board_replies = chr->val_handle;
        }
        return 0;
    }
    if (error->status != BLE_HS_EDONE) {
        board_failed(FC_BLE_STEP_DISCOVER, error->status);
    } else if (s_board_data == 0 || s_board_write == 0) {
        board_failed(FC_BLE_STEP_CHARACTERISTICS, (s_board_data == 0 ? 1 : 0) | (s_board_write == 0 ? 2 : 0));
    } else {
        board_subscribe(conn, s_board_data, arg);
    }
    return 0;
}

/* Every characteristic of the board (of all its services), for the three wanted. */
static void board_discover(uint16_t conn, void *arg)
{
    s_board_step = FC_BLE_STEP_DISCOVER;
    int rc = ble_gattc_disc_all_chrs(conn, 1, 0xffff, board_characteristic, arg);
    if (rc != 0) {
        board_failed(FC_BLE_STEP_DISCOVER, rc);
    }
}

static int board_mtu(uint16_t conn, const struct ble_gatt_error *error, uint16_t mtu, void *arg)
{
    if (!current(arg)) {
        return 0;
    }
    if (error->status == 0) {
        s_board_mtu = mtu;
    } else {
        ESP_LOGW(TAG, "the board's MTU exchange: status 0x%x (MTU %u)", error->status, ble_att_mtu(conn));
    }
    board_discover(conn, arg);
    return 0;
}

/* The board's connection's events (NimBLE's host task). */
static int board_gap_event(struct ble_gap_event *event, void *arg)
{
    switch (event->type) {
    case BLE_GAP_EVENT_CONNECT:
        if (!current(arg)) {
            if (event->connect.status == 0) {
                ble_gap_terminate(event->connect.conn_handle, BLE_ERR_REM_USER_CONN_TERM);
            }
            break;
        }
        if (event->connect.status != 0) {
            board_failed(FC_BLE_STEP_CONNECT, event->connect.status);
            break;
        }
        atomic_store(&s_board_conn, event->connect.conn_handle);
        log_connection("the board connected", event->connect.conn_handle);
        s_board_step = FC_BLE_STEP_MTU;
        if (ble_gattc_exchange_mtu(event->connect.conn_handle, board_mtu, arg) != 0) {
            board_discover(event->connect.conn_handle, arg);
        }
        break;
    case BLE_GAP_EVENT_DISCONNECT:
        if (event->disconnect.conn.conn_handle == atomic_load(&s_board_conn)) {
            atomic_store(&s_board_conn, FC_BLE_NONE);
            atomic_store(&s_board_reason, event->disconnect.reason);
            bool was_up = atomic_exchange(&s_board_up, false);
            ESP_LOGI(TAG, "the board disconnected (reason 0x%x)", event->disconnect.reason);
            /* Lost during the set-up, unless the set-up's failure ended it. */
            if (current(arg) && !was_up && s_board_step != FC_BLE_STEP_READY &&
                !(xEventGroupGetBits(s_board_bits) & FC_BLE_FAILED)) {
                board_failed(s_board_step, event->disconnect.reason);
            }
            xEventGroupSetBits(s_board_bits, FC_BLE_CLOSED);
        }
        break;
    case BLE_GAP_EVENT_NOTIFY_RX: {
        uint16_t attr = event->notify_rx.attr_handle;
        if (event->notify_rx.conn_handle == atomic_load(&s_board_conn) && attr != 0 &&
            (attr == s_board_data || attr == s_board_replies)) {
            size_t len = take(event->notify_rx.om, 0);
            if (len > 0) {
                push(s_board_data_in, s_message, len);
            }
        }
        break;
    }
    case BLE_GAP_EVENT_MTU:
        if (event->mtu.conn_handle == atomic_load(&s_board_conn)) {
            s_board_mtu = event->mtu.value;
        }
        break;
    default:
        break;
    }
    return 0;
}

/*
 * Scans up to `scan_ms` for a board whose advertised name holds `name_part`, and stops at the first
 * (PicoChess scans 10 s and takes the strongest; one board is the rule). `name` gets its name,
 * `address` its address (the most significant byte first), `rssi` its signal; `rc` NimBLE's error.
 */
esp_err_t fc_ble_board_find(const char *name_part, uint32_t scan_ms, char *name, size_t name_len,
                            uint8_t *address, int8_t *rssi, int *rc)
{
    *rc = 0;
    if (!atomic_load(&s_synced)) {
        return ESP_ERR_INVALID_STATE;
    }
    uint32_t attempt = atomic_fetch_add(&s_board_attempt, 1) + 1;
    xEventGroupClearBits(s_board_bits, FC_BLE_FOUND | FC_BLE_SCANNED);
    snprintf(s_board_name_part, sizeof(s_board_name_part), "%s", name_part);
    struct ble_gap_disc_params params;
    memset(&params, 0, sizeof(params));
    params.itvl = FC_BLE_SCAN_INTERVAL;
    params.window = FC_BLE_SCAN_WINDOW;
    params.filter_duplicates = 1;
    *rc = ble_gap_disc(s_own_addr_type, (int32_t)scan_ms, &params, board_scan_event,
                       (void *)(uintptr_t)attempt);
    if (*rc != 0) {
        return *rc == BLE_HS_EBUSY || *rc == BLE_HS_EALREADY ? ESP_ERR_INVALID_STATE : ESP_FAIL;
    }
    EventBits_t bits = xEventGroupWaitBits(s_board_bits, FC_BLE_FOUND | FC_BLE_SCANNED, pdFALSE, pdFALSE,
                                           pdMS_TO_TICKS(scan_ms + 1000));
    if (!(bits & FC_BLE_FOUND)) {
        if (ble_gap_disc_active()) {
            ble_gap_disc_cancel();
        }
        return ESP_ERR_NOT_FOUND;
    }
    snprintf(name, name_len, "%s", s_found_name);
    for (int i = 0; i < 6; i++) {
        address[i] = s_found_address.val[5 - i];
    }
    *rssi = s_found_rssi;
    return ESP_OK;
}

/*
 * Connects to the board last found, finds its characteristics (`data` notified with its position,
 * `write` written with commands, `replies` notified with its other answers, may be NULL or absent)
 * and subscribes to the notified ones, within `timeout_ms`. `step` gets where it stopped (the
 * FC_BLE_STEP_* values), `status` NimBLE's or the board's error there, `mtu` the connection's MTU.
 */
esp_err_t fc_ble_board_connect(const char *data, const char *write, const char *replies, uint32_t timeout_ms,
                               int *step, int *status, uint16_t *mtu)
{
    *status = 0;
    *mtu = 0;
    *step = FC_BLE_STEP_UUIDS;
    if (!atomic_load(&s_synced) || atomic_load(&s_board_conn) != FC_BLE_NONE) {
        return ESP_ERR_INVALID_STATE;
    }
    s_board_has_replies = replies != NULL && replies[0] != 0;
    if (!parse_uuid(&s_board_data_uuid, data) || !parse_uuid(&s_board_write_uuid, write) ||
        (s_board_has_replies && !parse_uuid(&s_board_replies_uuid, replies))) {
        return ESP_ERR_INVALID_ARG;
    }
    uint32_t attempt = atomic_fetch_add(&s_board_attempt, 1) + 1;
    xEventGroupClearBits(s_board_bits, FC_BLE_READY | FC_BLE_FAILED | FC_BLE_CLOSED | FC_BLE_WRITTEN);
    xMessageBufferReset(s_board_data_in);
    s_board_data = 0;
    s_board_write = 0;
    s_board_replies = 0;
    s_board_write_properties = 0;
    s_board_mtu = 0;
    s_board_status = 0;
    s_board_step = FC_BLE_STEP_CONNECT;
    atomic_store(&s_board_up, false);
    *step = FC_BLE_STEP_CONNECT;
    int rc = ble_gap_connect(s_own_addr_type, &s_found_address, FC_BLE_CONNECT_MS, NULL, board_gap_event,
                             (void *)(uintptr_t)attempt);
    if (rc != 0) {
        *status = rc;
        return rc == BLE_HS_EBUSY || rc == BLE_HS_EALREADY ? ESP_ERR_INVALID_STATE : ESP_FAIL;
    }
    EventBits_t bits =
        xEventGroupWaitBits(s_board_bits, FC_BLE_READY | FC_BLE_FAILED, pdFALSE, pdFALSE, pdMS_TO_TICKS(timeout_ms));
    *step = s_board_step;
    *status = s_board_status;
    if (bits & FC_BLE_READY) {
        *mtu = ble_att_mtu(atomic_load(&s_board_conn));
        return ESP_OK;
    }
    /* Given up: whatever comes of this attempt is no longer ours. */
    atomic_fetch_add(&s_board_attempt, 1);
    uint16_t conn = atomic_load(&s_board_conn);
    if (conn != FC_BLE_NONE) {
        ble_gap_terminate(conn, BLE_ERR_REM_USER_CONN_TERM);
    } else if (ble_gap_conn_active()) {
        ble_gap_conn_cancel();
    }
    return bits & FC_BLE_FAILED ? ESP_FAIL : ESP_ERR_TIMEOUT;
}

static int board_written(uint16_t conn, const struct ble_gatt_error *error, struct ble_gatt_attr *attr, void *arg)
{
    (void)conn;
    (void)attr;
    if ((uint32_t)(uintptr_t)arg == atomic_load(&s_board_write_id)) {
        atomic_store(&s_board_write_status, error->status);
        xEventGroupSetBits(s_board_bits, FC_BLE_WRITTEN);
    }
    return 0;
}

/*
 * Writes a command to the board, with a response (as PicoChess writes, `withResponse=True`) unless
 * the characteristic takes writes without response only; a command longer than the MTU allows as
 * a long write. Waits up to `timeout_ms` for the board's response. ESP_ERR_NOT_FOUND: the board is
 * gone. `status` gets NimBLE's or the board's error.
 */
esp_err_t fc_ble_board_write(const uint8_t *data, size_t len, uint32_t timeout_ms, int *status)
{
    *status = 0;
    uint16_t conn = atomic_load(&s_board_conn);
    if (!atomic_load(&s_board_up) || conn == FC_BLE_NONE) {
        return ESP_ERR_NOT_FOUND;
    }
    if (!(s_board_write_properties & BLE_GATT_CHR_PROP_WRITE) &&
        (s_board_write_properties & BLE_GATT_CHR_PROP_WRITE_NO_RSP)) {
        *status = ble_gattc_write_no_rsp_flat(conn, s_board_write, data, (uint16_t)len);
        return *status == 0 ? ESP_OK : *status == BLE_HS_ENOTCONN ? ESP_ERR_NOT_FOUND : ESP_FAIL;
    }
    uint32_t id = atomic_fetch_add(&s_board_write_id, 1) + 1;
    xEventGroupClearBits(s_board_bits, FC_BLE_WRITTEN);
    int rc;
    if (len + 3 <= ble_att_mtu(conn)) {
        rc = ble_gattc_write_flat(conn, s_board_write, data, (uint16_t)len, board_written, (void *)(uintptr_t)id);
    } else {
        struct os_mbuf *om = ble_hs_mbuf_from_flat(data, (uint16_t)len);
        rc = om == NULL ? BLE_HS_ENOMEM
                        : ble_gattc_write_long(conn, s_board_write, 0, om, board_written, (void *)(uintptr_t)id);
    }
    if (rc != 0) {
        *status = rc;
        return rc == BLE_HS_ENOTCONN ? ESP_ERR_NOT_FOUND : ESP_FAIL;
    }
    EventBits_t bits =
        xEventGroupWaitBits(s_board_bits, FC_BLE_WRITTEN | FC_BLE_CLOSED, pdFALSE, pdFALSE, pdMS_TO_TICKS(timeout_ms));
    if (bits & FC_BLE_WRITTEN) {
        *status = atomic_load(&s_board_write_status);
        return *status == 0 ? ESP_OK : ESP_ERR_INVALID_RESPONSE;
    }
    return bits & FC_BLE_CLOSED ? ESP_ERR_NOT_FOUND : ESP_ERR_TIMEOUT;
}

/*
 * What the board notified, one notification (at most `cap` bytes), waiting up to `timeout_ms`;
 * `len` 0 when nothing came. ESP_ERR_NOT_FOUND once the board is gone and all it sent is read;
 * `reason` gets the disconnection's reason then.
 */
esp_err_t fc_ble_board_read(uint8_t *buf, size_t cap, uint32_t timeout_ms, size_t *len, int *reason)
{
    *len = 0;
    *reason = 0;
    size_t got = xMessageBufferReceive(s_board_data_in, buf, cap, pdMS_TO_TICKS(timeout_ms));
    if (got == 0 && xMessageBufferNextLengthBytes(s_board_data_in) > cap) {
        got = xMessageBufferReceive(s_board_data_in, s_board_read, sizeof(s_board_read), 0);
        if (got > cap) {
            atomic_fetch_add(&s_dropped, (uint32_t)(got - cap));
            got = cap;
        }
        memcpy(buf, s_board_read, got);
    }
    *len = got;
    if (got == 0 && !atomic_load(&s_board_up)) {
        *reason = atomic_load(&s_board_reason);
        return ESP_ERR_NOT_FOUND;
    }
    return ESP_OK;
}

/* Disconnects from the board, waiting up to a second for it. */
void fc_ble_board_close(void)
{
    atomic_store(&s_board_up, false);
    atomic_fetch_add(&s_board_attempt, 1);
    uint16_t conn = atomic_load(&s_board_conn);
    if (conn != FC_BLE_NONE && ble_gap_terminate(conn, BLE_ERR_REM_USER_CONN_TERM) == 0) {
        xEventGroupWaitBits(s_board_bits, FC_BLE_CLOSED, pdFALSE, pdFALSE, pdMS_TO_TICKS(1000));
    }
}
