/*
 * FemtoChess's thin C interface to NimBLE, ESP-IDF's Bluetooth LE host, for the firmware's Rust
 * (boards/corep4x/src/ble.rs).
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
 * The peripheral, the Pegasus emulation: one service with a characteristic the phone writes and one
 * we notify (the Nordic UART service; its UUIDs and the name come from the Rust side,
 * `femtochess_eboard_proto::pegasus`), advertised while no phone is connected: the flags and the
 * service's UUID in the advertisement, the name in the scan response (both do not fit in one).
 *
 * NimBLE's callbacks run in its host task and do little: they copy what came into a message buffer
 * the Rust side reads, or start advertising again. The message buffer has one writer (the host
 * task) and one reader (the application's thread).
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

/* What the message buffer holds, and its largest message (ATT's largest value, 512). */
#define FC_BLE_BUFFER 2048
#define FC_BLE_MESSAGE 512

/* The phone's events (`ble.rs`'s `uart`), each message's first byte. */
#define FC_BLE_UART_CONNECTED 1
#define FC_BLE_UART_DISCONNECTED 2
#define FC_BLE_UART_RECEIVED 3

/* Advertising every 100 to 150 ms: found within a second, the radio left to Wi-Fi meanwhile. */
#define FC_BLE_ADV_MIN BLE_GAP_ADV_ITVL_MS(100)
#define FC_BLE_ADV_MAX BLE_GAP_ADV_ITVL_MS(150)

/* A notification that finds no buffer is tried again every 10 ms, 50 times at most. */
#define FC_BLE_NOTIFY_RETRY_MS 10
#define FC_BLE_NOTIFY_TRIES 50

#define FC_BLE_NONE BLE_HS_CONN_HANDLE_NONE

/* What the Rust side reads of the controller (`ble.rs`'s `ffi::Info`). */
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
static _Atomic uint32_t s_dropped;      /* bytes that found no room in the message buffer */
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

static int uart_gap_event(struct ble_gap_event *event, void *arg);

/* Writes `len` bytes as one message, or counts them dropped. Host task only. */
static void push(MessageBufferHandle_t buffer, const uint8_t *data, size_t len)
{
    if (buffer == NULL || xMessageBufferSend(buffer, data, len, 0) != len) {
        atomic_fetch_add(&s_dropped, (uint32_t)len);
    }
}

/* Copies an mbuf (a write) into `s_message` after `header` bytes, at most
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
    if (s_sync == NULL || s_uart_events == NULL) {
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

/* Bytes that found no room in the message buffer since the start. */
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
