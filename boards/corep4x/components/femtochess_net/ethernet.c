// CoreP4X RJ45 (#223). The event loop and TCP/IP stack are shared with Wi-Fi.
#include <stdatomic.h>
#include "esp_event.h"
#include "esp_eth.h"
#include "esp_eth_mac_esp.h"
#include "esp_eth_phy_ip101.h"
#include "esp_heap_caps.h"
#include "esp_log.h"
#include "esp_netif.h"
#include "esp_sntp.h"

static const char *TAG = "ethernet";
static _Atomic(esp_netif_t *) wired;

// The interface lives until reboot. Check link state too: the lost-IP event
// can be deferred and esp_netif can return a cached lease while down.
uint32_t fc_ethernet_ip(void)
{
    esp_netif_t *netif = atomic_load(&wired);
    esp_netif_ip_info_t info;
    if (!netif || !esp_netif_is_netif_up(netif) ||
        esp_netif_get_ip_info(netif, &info) != ESP_OK) {
        return 0;
    }
    return info.ip.addr;
}

static void got_ip(void *arg, esp_event_base_t base, int32_t id, void *data)
{
    ip_event_got_ip_t *event = data;
    if (event->esp_netif == arg) {
        ESP_LOGI(TAG, "address " IPSTR, IP2STR(&event->ip_info.ip));
        esp_sntp_restart();
    }
}

esp_err_t fc_ethernet_start(esp_eth_handle_t *out)
{
    eth_esp32_emac_config_t emac = ETH_ESP32_EMAC_DEFAULT_CONFIG();
    emac.smi_gpio.mdc_num = 31;
    emac.smi_gpio.mdio_num = 36;
    emac.clock_config.rmii.clock_gpio = 32;
    emac.emac_dataif_gpio.rmii = (eth_mac_rmii_gpio_config_t) {
        .tx_en_num = 33, .txd0_num = 41, .txd1_num = 35,
        .crs_dv_num = 28, .rxd0_num = 29, .rxd1_num = 30,
    };
    eth_mac_config_t mac_config = ETH_MAC_DEFAULT_CONFIG();
    eth_phy_config_t phy_config = ETH_PHY_DEFAULT_CONFIG();
    phy_config.phy_addr = 1;
    phy_config.reset_gpio_num = 52;

    esp_err_t err = ESP_ERR_NO_MEM;
    esp_eth_handle_t driver = NULL;
    esp_eth_netif_glue_handle_t glue = NULL;
    esp_netif_t *netif = NULL;
    esp_event_handler_instance_t handler = NULL;
    const unsigned caps = MALLOC_CAP_DMA | MALLOC_CAP_INTERNAL;
    size_t before = heap_caps_get_free_size(caps);
    esp_eth_mac_t *mac = esp_eth_mac_new_esp32(&emac, &mac_config);
    if (!mac) return err;
    ESP_LOGI(TAG, "EMAC: %u DMA buffer bytes, internal DMA heap %u -> %u",
             CONFIG_ETH_DMA_BUFFER_SIZE * (CONFIG_ETH_DMA_RX_BUFFER_NUM + CONFIG_ETH_DMA_TX_BUFFER_NUM),
             (unsigned)before, (unsigned)heap_caps_get_free_size(caps));
    esp_eth_phy_t *phy = esp_eth_phy_new_ip101(&phy_config);
    if (!phy) goto fail;
    esp_eth_config_t config = ETH_DEFAULT_CONFIG(mac, phy);
    err = esp_eth_driver_install(&config, &driver);
    if (err != ESP_OK) goto fail;

    esp_netif_inherent_config_t base = ESP_NETIF_INHERENT_DEFAULT_ETH();
    base.route_prio = 150; // station 100, AP 10
    esp_netif_config_t cfg = ESP_NETIF_DEFAULT_ETH();
    cfg.base = &base;
    netif = esp_netif_new(&cfg);
    glue = esp_eth_new_netif_glue(driver);
    if (!netif || !glue) {
        err = ESP_ERR_NO_MEM;
        goto fail;
    }
    err = esp_netif_attach(netif, glue);
    if (err != ESP_OK) goto fail;
    err = esp_event_handler_instance_register(IP_EVENT, IP_EVENT_ETH_GOT_IP, got_ip, netif, &handler);
    if (err != ESP_OK) goto fail;
    err = esp_eth_start(driver);
    if (err != ESP_OK) goto fail;
    *out = driver;
    atomic_store(&wired, netif);
    ESP_LOGI(TAG, "IP101 ready, waiting for link and DHCP");
    return ESP_OK;

fail:
    if (handler) esp_event_handler_instance_unregister(IP_EVENT, IP_EVENT_ETH_GOT_IP, handler);
    if (glue) esp_eth_del_netif_glue(glue);
    if (netif) esp_netif_destroy(netif);
    if (driver && esp_eth_driver_uninstall(driver) != ESP_OK) return err;
    if (phy) phy->del(phy);
    mac->del(mac);
    return err;
}
