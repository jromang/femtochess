/*
 * FemtoChess's thin C interface to the CoreP4X's screen, for the firmware's Rust
 * (boards/corep4x/src/ffi/lcd.rs and touch.rs): the LCD and the touch panel set up as M5Stack's
 * factory firmware sets them up (github.com/m5stack/M5CoreP4X-UserDemo,
 * components/m5_corep4_component: `lcd_init()` and `touch_init()` of m5_corep4_component.cpp, the
 * values of m5_corep4_component.h and m5_corep4_pinmap.h), with M5Stack's drivers beside this
 * component: esp_lcd_st7102 (with M5Stack's initialisation sequence, `st7102_init_cmds` of its
 * header) and esp_lcd_touch_cst3xx, over ESP-IDF's MIPI-DSI and I2C panel IO.
 *
 * Where these functions differ from the factory firmware, it is said at the function. Throughout:
 * a failure returns its error and the step it happened at, and deletes what was created so far,
 * where the factory firmware aborts (`ESP_ERROR_CHECK`).
 */
#include <string.h>

#include "driver/gpio.h"
#include "driver/i2c_master.h"
#include "esp_attr.h"
#include "esp_err.h"
#include "esp_lcd_io_i2c.h"
#include "esp_lcd_mipi_dsi.h"
#include "esp_lcd_panel_io.h"
#include "esp_lcd_panel_ops.h"
#include "esp_lcd_st7102.h"
#include "esp_lcd_touch.h"
#include "esp_lcd_touch_cst3xx.h"
#include "esp_ldo_regulator.h"
#include "freertos/FreeRTOS.h"
#include "freertos/semphr.h"

/* ---- The factory firmware's values (m5_corep4_component.h, m5_corep4_pinmap.h) ---- */

#define LCD_MIPI_DSI_PHY_PWR_LDO_CHAN 3          /* the schematic's ESP_LDO3 */
#define LCD_MIPI_DSI_PHY_PWR_LDO_VOLTAGE_MV 2500
#define LCD_MIPI_DSI_LANE_NUM 2
#define LCD_MIPI_DSI_LCD_H_RES 480
#define LCD_MIPI_DSI_LCD_V_RES 480
#define LCD_MIPI_DSI_LCD_HSYNC 2
#define LCD_MIPI_DSI_LCD_HBP 40
#define LCD_MIPI_DSI_LCD_HFP 40
#define LCD_MIPI_DSI_LCD_VSYNC 4
#define LCD_MIPI_DSI_LCD_VBP 8
#define LCD_MIPI_DSI_LCD_VFP 200
#define LCD_MIPI_DSI_DPI_CLK_MHZ 24
#define LCD_MIPI_DSI_LANE_BITRATE_MBPS 700
#define LCD_MIPI_DSI_COLOR_DEPTH LCD_COLOR_FMT_RGB565
#define LCD_COLOR_SPACE LCD_RGB_ELEMENT_ORDER_RGB
#define LCD_BITS_PER_PIXEL 16
#define LCD_RST_PIN_NUM GPIO_NUM_NC   /* the LCD's reset is on the I/O expander (src/board.rs) */
#define Pin_P4_TP_INT GPIO_NUM_1      /* the touch panel's interrupt, LP GPIO 1 */

/* The factory firmware's frame buffers: two, in PSRAM, allocated by the DPI driver. */
#define FC_LCD_FRAME_BUFFERS 2

/* What the Rust side logs of the set-up. */
typedef struct {
    uint32_t width;
    uint32_t height;
    uint32_t lanes;
    uint32_t lane_mbps;
    uint32_t pixel_clock_mhz;
    uint32_t h_total; /* pixels a line, the blanking included */
    uint32_t v_total; /* lines a frame, the blanking included */
    uint32_t ldo_channel;
    uint32_t ldo_mv;
    void *frame_buffers[FC_LCD_FRAME_BUFFERS];
} fc_lcd_info_t;

/* The steps of the LCD's set-up, for the Rust side to say which failed. */
enum {
    FC_LCD_STEP_LDO = 1,
    FC_LCD_STEP_BUS,
    FC_LCD_STEP_IO,
    FC_LCD_STEP_PANEL,
    FC_LCD_STEP_RESET,
    FC_LCD_STEP_INIT,
    FC_LCD_STEP_ON,
    FC_LCD_STEP_CALLBACKS,
    FC_LCD_STEP_BUFFERS,
};

/* The steps of the touch panel's set-up. */
enum {
    FC_TOUCH_STEP_IO = 1,
    FC_TOUCH_STEP_DRIVER,
    FC_TOUCH_STEP_INTERRUPT,
};

static esp_ldo_channel_handle_t s_ldo = NULL;
static esp_lcd_dsi_bus_handle_t s_bus = NULL;
static esp_lcd_panel_io_handle_t s_dbi = NULL;
static esp_lcd_panel_handle_t s_panel = NULL;
static void *s_frame_buffers[FC_LCD_FRAME_BUFFERS];

/* Frames sent to the panel: counted at the end of each (the DMA restarted on the frame buffer to
 * show, `on_frame_buf_complete`), and a semaphore for the task that waits for one. */
static volatile uint32_t s_frames = 0;
static SemaphoreHandle_t s_frame_sent = NULL;

static esp_lcd_panel_io_handle_t s_touch_io = NULL;
static esp_lcd_touch_handle_t s_touch = NULL;
static volatile uint32_t s_touch_interrupts = 0;

/* In interrupt context, as the DPI driver calls it after restarting its DMA for the next frame:
 * the frame buffer it read until now is free. In IRAM like the factory firmware's touch callback
 * (lvgl_port's), so that CONFIG_LCD_DSI_ISR_CACHE_SAFE can be turned on. */
static IRAM_ATTR bool fc_lcd_frame_sent(esp_lcd_panel_handle_t panel, esp_lcd_dpi_panel_event_data_t *edata,
                                        void *user_ctx)
{
    (void)panel;
    (void)edata;
    (void)user_ctx;
    __atomic_add_fetch(&s_frames, 1, __ATOMIC_RELEASE);
    BaseType_t woken = pdFALSE;
    xSemaphoreGiveFromISR(s_frame_sent, &woken);
    return woken == pdTRUE;
}

/* Deletes what `fc_lcd_start` created, in the order of the factory firmware's clean-up. */
static void fc_lcd_delete(void)
{
    if (s_panel) {
        esp_lcd_panel_del(s_panel);
        s_panel = NULL;
    }
    if (s_dbi) {
        esp_lcd_panel_io_del(s_dbi);
        s_dbi = NULL;
    }
    if (s_bus) {
        esp_lcd_del_dsi_bus(s_bus);
        s_bus = NULL;
    }
    if (s_ldo) {
        esp_ldo_release_channel(s_ldo);
        s_ldo = NULL;
    }
}

/*
 * `lcd_init()`: the MIPI DSI PHY's LDO, the DSI bus, the DBI panel IO for the commands, the DPI
 * panel through the ST7102's driver (two frame buffers), its reset (a software reset: its reset
 * line is the expander's, pulsed before), its initialisation (the DPI's video mode started, then
 * the vendor's sequence), the display on. Then the end of each frame counted (`fc_lcd_frames`),
 * where the factory firmware counts the copies into its frame buffer (`on_color_trans_done`),
 * and the frame buffers' addresses in `info`.
 *
 * The factory firmware then clears the screen (`lcd_clear(false)`, black lines copied into the
 * shown frame buffer): the DPI driver's frame buffers are black already (allocated zeroed and
 * written back), so this does not.
 */
esp_err_t fc_lcd_start(int *step, fc_lcd_info_t *info)
{
    esp_err_t ret;
    if (s_panel != NULL) {
        return ESP_ERR_INVALID_STATE;
    }
    if (s_frame_sent == NULL) {
        s_frame_sent = xSemaphoreCreateBinary();
        if (s_frame_sent == NULL) {
            *step = FC_LCD_STEP_CALLBACKS;
            return ESP_ERR_NO_MEM;
        }
    }

    *step = FC_LCD_STEP_LDO;
    esp_ldo_channel_config_t ldo_mipi_phy_config;
    memset(&ldo_mipi_phy_config, 0, sizeof(ldo_mipi_phy_config));
    ldo_mipi_phy_config.chan_id = LCD_MIPI_DSI_PHY_PWR_LDO_CHAN;
    ldo_mipi_phy_config.voltage_mv = LCD_MIPI_DSI_PHY_PWR_LDO_VOLTAGE_MV;
    ret = esp_ldo_acquire_channel(&ldo_mipi_phy_config, &s_ldo);
    if (ret != ESP_OK) {
        goto err;
    }

    *step = FC_LCD_STEP_BUS;
    esp_lcd_dsi_bus_config_t bus_config;
    memset(&bus_config, 0, sizeof(bus_config));
    bus_config.bus_id = 0;
    bus_config.num_data_lanes = LCD_MIPI_DSI_LANE_NUM;
    bus_config.lane_bit_rate_mbps = LCD_MIPI_DSI_LANE_BITRATE_MBPS;
    bus_config.flags.clock_lane_force_hs = 0;
    ret = esp_lcd_new_dsi_bus(&bus_config, &s_bus);
    if (ret != ESP_OK) {
        goto err;
    }

    *step = FC_LCD_STEP_IO;
    esp_lcd_dbi_io_config_t dbi_config = {
        .virtual_channel = 0,
        .lcd_cmd_bits = 8,
        .lcd_param_bits = 8,
    };
    ret = esp_lcd_new_panel_io_dbi(s_bus, &dbi_config, &s_dbi);
    if (ret != ESP_OK) {
        goto err;
    }

    *step = FC_LCD_STEP_PANEL;
    esp_lcd_dpi_panel_config_t dpi_config;
    memset(&dpi_config, 0, sizeof(dpi_config));
    dpi_config.virtual_channel = 0;
    dpi_config.dpi_clk_src = MIPI_DSI_DPI_CLK_SRC_DEFAULT;
    dpi_config.dpi_clock_freq_mhz = LCD_MIPI_DSI_DPI_CLK_MHZ;
    dpi_config.in_color_format = LCD_MIPI_DSI_COLOR_DEPTH;
    dpi_config.out_color_format = LCD_MIPI_DSI_COLOR_DEPTH;
    dpi_config.num_fbs = FC_LCD_FRAME_BUFFERS;
    /* Burst mode with sync pulses: the only mode of ESP-IDF v6.1's driver, which the factory
     * firmware runs with; a setting since v6.1.1, whose default it is. */
    dpi_config.video_burst_type = MIPI_DSI_VIDEO_BURST_WITH_SYNC_PULSES;
    dpi_config.video_timing.h_size = LCD_MIPI_DSI_LCD_H_RES;
    dpi_config.video_timing.v_size = LCD_MIPI_DSI_LCD_V_RES;
    dpi_config.video_timing.hsync_pulse_width = LCD_MIPI_DSI_LCD_HSYNC;
    dpi_config.video_timing.hsync_back_porch = LCD_MIPI_DSI_LCD_HBP;
    dpi_config.video_timing.hsync_front_porch = LCD_MIPI_DSI_LCD_HFP;
    dpi_config.video_timing.vsync_pulse_width = LCD_MIPI_DSI_LCD_VSYNC;
    dpi_config.video_timing.vsync_back_porch = LCD_MIPI_DSI_LCD_VBP;
    dpi_config.video_timing.vsync_front_porch = LCD_MIPI_DSI_LCD_VFP;

    st7102_vendor_config_t vendor_config;
    memset(&vendor_config, 0, sizeof(vendor_config));
    vendor_config.init_cmds = st7102_init_cmds;
    vendor_config.init_cmds_size = sizeof(st7102_init_cmds) / sizeof(st7102_init_cmds[0]);
    vendor_config.init_in_command_mode = false;
    vendor_config.mipi_config.dsi_bus = s_bus;
    vendor_config.mipi_config.dpi_config = &dpi_config;

    esp_lcd_panel_dev_config_t lcd_dev_config;
    memset(&lcd_dev_config, 0, sizeof(lcd_dev_config));
    lcd_dev_config.reset_gpio_num = LCD_RST_PIN_NUM;
    lcd_dev_config.rgb_ele_order = LCD_COLOR_SPACE;
    lcd_dev_config.bits_per_pixel = LCD_BITS_PER_PIXEL;
    lcd_dev_config.data_endian = (lcd_rgb_data_endian_t)0;
    lcd_dev_config.vendor_config = &vendor_config;
    ret = esp_lcd_new_panel_st7102(s_dbi, &lcd_dev_config, &s_panel);
    if (ret != ESP_OK) {
        goto err;
    }

    *step = FC_LCD_STEP_RESET;
    ret = esp_lcd_panel_reset(s_panel);
    if (ret != ESP_OK) {
        goto err;
    }
    *step = FC_LCD_STEP_INIT;
    ret = esp_lcd_panel_init(s_panel);
    if (ret != ESP_OK) {
        goto err;
    }
    *step = FC_LCD_STEP_ON;
    ret = esp_lcd_panel_disp_on_off(s_panel, true);
    if (ret != ESP_OK) {
        goto err;
    }

    *step = FC_LCD_STEP_CALLBACKS;
    esp_lcd_dpi_panel_event_callbacks_t callbacks;
    memset(&callbacks, 0, sizeof(callbacks));
    callbacks.on_frame_buf_complete = fc_lcd_frame_sent;
    ret = esp_lcd_dpi_panel_register_event_callbacks(s_panel, &callbacks, NULL);
    if (ret != ESP_OK) {
        goto err;
    }

    *step = FC_LCD_STEP_BUFFERS;
    ret = esp_lcd_dpi_panel_get_frame_buffer(s_panel, FC_LCD_FRAME_BUFFERS, &s_frame_buffers[0],
                                             &s_frame_buffers[1]);
    if (ret != ESP_OK) {
        goto err;
    }

    memset(info, 0, sizeof(*info));
    info->width = LCD_MIPI_DSI_LCD_H_RES;
    info->height = LCD_MIPI_DSI_LCD_V_RES;
    info->lanes = LCD_MIPI_DSI_LANE_NUM;
    info->lane_mbps = LCD_MIPI_DSI_LANE_BITRATE_MBPS;
    info->pixel_clock_mhz = LCD_MIPI_DSI_DPI_CLK_MHZ;
    info->h_total = LCD_MIPI_DSI_LCD_H_RES + LCD_MIPI_DSI_LCD_HSYNC + LCD_MIPI_DSI_LCD_HBP +
                    LCD_MIPI_DSI_LCD_HFP;
    info->v_total = LCD_MIPI_DSI_LCD_V_RES + LCD_MIPI_DSI_LCD_VSYNC + LCD_MIPI_DSI_LCD_VBP +
                    LCD_MIPI_DSI_LCD_VFP;
    info->ldo_channel = LCD_MIPI_DSI_PHY_PWR_LDO_CHAN;
    info->ldo_mv = LCD_MIPI_DSI_PHY_PWR_LDO_VOLTAGE_MV;
    for (int i = 0; i < FC_LCD_FRAME_BUFFERS; i++) {
        info->frame_buffers[i] = s_frame_buffers[i];
    }
    return ESP_OK;

err:
    fc_lcd_delete();
    return ret;
}

/*
 * Shows `frame_buffer`, one of the two `fc_lcd_start` gave, from the next frame on: the DPI
 * driver writes the CPU's cache back to it (whole) and points its DMA at it when the frame being
 * sent ends (`esp_lcd_panel_draw_bitmap` given its own frame buffer copies nothing). The number
 * of frames sent so far, read after: the other frame buffer is free once two more are.
 */
esp_err_t fc_lcd_show(const void *frame_buffer, uint32_t *frames)
{
    if (s_panel == NULL) {
        return ESP_ERR_INVALID_STATE;
    }
    esp_err_t ret = esp_lcd_panel_draw_bitmap(s_panel, 0, 0, LCD_MIPI_DSI_LCD_H_RES, LCD_MIPI_DSI_LCD_V_RES,
                                              frame_buffer);
    *frames = __atomic_load_n(&s_frames, __ATOMIC_ACQUIRE);
    return ret;
}

/* The number of frames sent to the panel so far. */
uint32_t fc_lcd_frames(void)
{
    return __atomic_load_n(&s_frames, __ATOMIC_ACQUIRE);
}

/* Waits until more than `frames` frames have been sent, `timeout_ms` at most: whether they
 * have. */
bool fc_lcd_wait_frames(uint32_t frames, uint32_t timeout_ms)
{
    TickType_t start = xTaskGetTickCount();
    TickType_t timeout = pdMS_TO_TICKS(timeout_ms);
    while ((int32_t)(__atomic_load_n(&s_frames, __ATOMIC_ACQUIRE) - frames) <= 0) {
        TickType_t waited = xTaskGetTickCount() - start;
        if (s_frame_sent == NULL || waited >= timeout) {
            return false;
        }
        xSemaphoreTake(s_frame_sent, timeout - waited);
    }
    return true;
}

/* In interrupt context, on the touch panel's interrupt (GPIO 1 falling: a report ready). */
static void IRAM_ATTR fc_touch_interrupt(esp_lcd_touch_handle_t tp)
{
    (void)tp;
    __atomic_add_fetch(&s_touch_interrupts, 1, __ATOMIC_RELEASE);
}

/*
 * `touch_init()`: the CST3530's panel IO on the I2C master bus `bus` (the bus tools', shared) at
 * 0x58, 400 kHz, its driver (which writes its mode registers and reads its information block,
 * logged by the driver as "CST3XX"), the coordinates mirrored in x and y on 480 × 480, the
 * interrupt pin GPIO 1 (active low). Then its interrupt counted (`fc_touch_interrupts`), as the
 * factory firmware's LVGL port registers it (`lvgl_port_add_touch()`).
 *
 * One difference: each I2C transaction gives up after `timeout_ms` (the factory firmware's wait
 * for ever), so that a stuck bus does not stop the application.
 */
esp_err_t fc_touch_start(i2c_master_bus_handle_t bus, uint32_t timeout_ms, int *step)
{
    esp_err_t ret;
    if (s_touch != NULL) {
        return ESP_ERR_INVALID_STATE;
    }

    *step = FC_TOUCH_STEP_IO;
    esp_lcd_panel_io_i2c_config_t tp_io_config;
    memset(&tp_io_config, 0, sizeof(tp_io_config));
    tp_io_config.dev_addr = ESP_LCD_TOUCH_IO_I2C_CST3XX_ADDRESS;
    tp_io_config.control_phase_bytes = 1;
    tp_io_config.dc_bit_offset = 0;
    tp_io_config.lcd_cmd_bits = 8;
    tp_io_config.lcd_param_bits = 8;
    tp_io_config.flags.dc_low_on_data = 0;
    tp_io_config.flags.disable_control_phase = 1;
    tp_io_config.on_color_trans_done = NULL;
    tp_io_config.user_ctx = NULL;
    tp_io_config.scl_speed_hz = 400000;
    tp_io_config.transaction_timeout_ms = (int)timeout_ms;
    const esp_lcd_touch_config_t tp_cfg = {
        .x_max = 480,
        .y_max = 480,
        .rst_gpio_num = GPIO_NUM_NC,
        .int_gpio_num = Pin_P4_TP_INT,
        .levels = {
            .reset = 0,
            .interrupt = 0,
        },
        .flags = {
            .swap_xy = 0,
            .mirror_x = 1,
            .mirror_y = 1,
        },
        .process_coordinates = NULL,
        .interrupt_callback = NULL,
        .user_data = NULL,
        .driver_data = NULL,
    };
    ret = esp_lcd_new_panel_io_i2c(bus, &tp_io_config, &s_touch_io);
    if (ret != ESP_OK) {
        return ret;
    }

    *step = FC_TOUCH_STEP_DRIVER;
    ret = esp_lcd_touch_new_i2c_cst3xx(s_touch_io, &tp_cfg, &s_touch);
    if (ret != ESP_OK || s_touch == NULL) {
        s_touch = NULL;
        esp_lcd_panel_io_del(s_touch_io);
        s_touch_io = NULL;
        return ret != ESP_OK ? ret : ESP_FAIL;
    }

    /* Without its interrupt, the touch panel is read at each of the application's ticks: not a
     * failure of the set-up. */
    *step = FC_TOUCH_STEP_INTERRUPT;
    return esp_lcd_touch_register_interrupt_callback_with_data(s_touch, fc_touch_interrupt, NULL);
}

/* The number of the touch panel's interrupts so far. */
uint32_t fc_touch_interrupts(void)
{
    return __atomic_load_n(&s_touch_interrupts, __ATOMIC_ACQUIRE);
}

/* The interrupt pin's level (1: idle, 0: a report ready), for the log. */
int fc_touch_interrupt_level(void)
{
    return gpio_get_level(Pin_P4_TP_INT);
}

/* Reads the touch panel (`esp_lcd_touch_read_data`, then `esp_lcd_touch_get_data`, as the
 * factory firmware's LVGL port reads it): the number of fingers down in *count, the first's
 * coordinates (mirrored as set up) in *x, *y. */
esp_err_t fc_touch_read(uint8_t *count, uint16_t *x, uint16_t *y)
{
    *count = 0;
    if (s_touch == NULL) {
        return ESP_ERR_INVALID_STATE;
    }
    esp_err_t ret = esp_lcd_touch_read_data(s_touch);
    if (ret != ESP_OK) {
        return ret;
    }
    esp_lcd_touch_point_data_t points[CONFIG_ESP_LCD_TOUCH_MAX_POINTS];
    memset(points, 0, sizeof(points));
    ret = esp_lcd_touch_get_data(s_touch, points, count, CONFIG_ESP_LCD_TOUCH_MAX_POINTS);
    if (ret != ESP_OK) {
        *count = 0;
        return ret;
    }
    if (*count > 0) {
        *x = points[0].x;
        *y = points[0].y;
    }
    return ESP_OK;
}
