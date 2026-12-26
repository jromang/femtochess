/*
 * FemtoChess's thin C interface to the CoreP4X's sound, for the firmware's Rust
 * (boards/corep4x/src/ffi/audio.rs): the ES8311 codec's DAC fed over I2S, set up as M5Stack's factory
 * firmware sets it up (github.com/m5stack/M5CoreP4X-UserDemo at 2bd4c443: the audio part of
 * `main/main.cpp`'s `app_main()`, and `components/otool_esp_component/otool_audio`'s
 * `audio_tools::audio_system_init()`, `i2s_channel_init()`, `i2s_tx_init()`, `es8311_init()` and
 * `set_volume()`; the pins of `components/m5_corep4_component/m5_corep4_pinmap.h`), with
 * Espressif's esp_codec_dev (its ES8311 driver, its I2C control and I2S data interfaces).
 *
 * The loudspeaker's amplifier (AW8737A) is not the codec's: its enable is on the I/O expander,
 * switched by the Rust side (`board.rs`), as the factory firmware switches it through its own
 * callback (its codec configuration has no PA pin).
 *
 * Where these functions differ from the factory firmware, it is said at the function. Throughout:
 * a failure returns its error and the step it happened at, and deletes what was created so far,
 * where the factory firmware logs it and goes on.
 */
#include <stdbool.h>
#include <stdint.h>
#include <string.h>

#include "driver/i2c_master.h"
#include "driver/i2s_std.h"
#include "es7210_adc.h"
#include "es8311_codec.h"
#include "esp_codec_dev.h"
#include "esp_codec_dev_defaults.h"
#include "esp_err.h"

/* ---- The factory firmware's values (m5_corep4_pinmap.h, otool_audio) ---- */

#define FC_AUDIO_I2S_PORT I2S_NUM_0
#define Pin_P4_I2S_MCLK_PIN GPIO_NUM_2
#define Pin_P4_I2S_BCLK_PIN GPIO_NUM_6
#define Pin_P4_I2S_DATA_WS_PIN GPIO_NUM_4
/* `Pin_P4_I2S_DATA_IN_PIN`: the factory firmware's audio tools cross the data pins
 * (`i2s_cross_data_pins`, true "because of the board's wiring"), so its "data in" pin is the one
 * it transmits on: the ES8311's DSDIN. */
#define Pin_P4_I2S_DATA_IN_PIN GPIO_NUM_3
/* `Pin_P4_I2S_DATA_OUT_PIN`: the one it receives on, the ES7210's data, when the microphones are
 * asked for (`fc_audio_start`). */
#define Pin_P4_I2S_DATA_OUT_PIN GPIO_NUM_5

/* `AUDIO_I2S_DMA_DESC_NUM` and `AUDIO_I2S_DMA_FRAME_NUM` of audio_tools.cpp: six buffers of 256
 * frames, in internal DMA-capable RAM (the I2S driver's). */
#define FC_AUDIO_DMA_BUFFERS 6
#define FC_AUDIO_DMA_FRAMES 256

/* `audio_system_init(…, AUDIO_SAMPLE_RATE_16K, I2S_DATA_BIT_WIDTH_32BIT)` and
 * `es8311_init(AUDIO_CHANNELS_STEREO, ES8311_MODE_DAC)`: 32-bit samples, two channels. */
#define FC_AUDIO_BITS 32
#define FC_AUDIO_CHANNELS 2
/* `I2S_STD_CLK_DEFAULT_CONFIG`'s and the ES8311 driver's default (`mclk_div` 0): MCLK = 256 × the
 * rate. */
#define FC_AUDIO_MCLK_MULTIPLE 256

/* The ES8311's registers read back for the log: its clocks (0x01, 0x02, 0x05), its serial input
 * (0x09), its power (0x0D, 0x12), its output (0x13), the DAC's mute and volume (0x31, 0x32). */
#define FC_AUDIO_REGISTERS 9
static const uint8_t FC_AUDIO_REGISTER_LIST[FC_AUDIO_REGISTERS] = {0x01, 0x02, 0x05, 0x09, 0x0D, 0x12,
                                                                    0x13, 0x31, 0x32};

/* What the Rust side logs of the set-up. */
typedef struct {
    uint32_t rate;
    uint32_t mclk_hz;
    uint32_t bclk_hz;
    uint32_t bits;
    uint32_t channels;
    uint32_t dma_buffers;
    uint32_t dma_frames;
    int32_t volume;
    int32_t mclk_pin;
    int32_t bclk_pin;
    int32_t ws_pin;
    int32_t dout_pin;
    uint8_t address;      /* 7 bits */
    uint8_t chip_id[2];   /* registers 0xFD and 0xFE */
    uint8_t chip_version; /* register 0xFF */
    uint8_t register_numbers[FC_AUDIO_REGISTERS];
    uint8_t registers[FC_AUDIO_REGISTERS];
} fc_audio_info_t;

/* The steps of the set-up, for the Rust side to say which failed. */
enum {
    FC_AUDIO_STEP_CHANNEL = 1,
    FC_AUDIO_STEP_STD,
    FC_AUDIO_STEP_ENABLE,
    FC_AUDIO_STEP_DATA,
    FC_AUDIO_STEP_CONTROL,
    FC_AUDIO_STEP_IDENTITY,
    FC_AUDIO_STEP_CODEC,
    FC_AUDIO_STEP_DEVICE,
    FC_AUDIO_STEP_VOLUME,
    FC_AUDIO_STEP_OPEN,
};

static i2s_chan_handle_t s_tx = NULL;
static i2s_chan_handle_t s_rx = NULL;
static const audio_codec_ctrl_if_t *s_mic_ctrl_if = NULL;
static const audio_codec_if_t *s_mic_codec_if = NULL;
static esp_codec_dev_handle_t s_mic_dev = NULL;
static const audio_codec_data_if_t *s_data_if = NULL;
static const audio_codec_ctrl_if_t *s_ctrl_if = NULL;
static const audio_codec_gpio_if_t *s_gpio_if = NULL;
static const audio_codec_if_t *s_codec_if = NULL;
static esp_codec_dev_handle_t s_dev = NULL;

/* Switches the microphones off and deletes their device; the I2S channel stays, for a next
 * `fc_audio_microphones_start`. */
void fc_audio_microphones_stop(void)
{
    if (s_mic_dev) {
        esp_codec_dev_close(s_mic_dev);
        esp_codec_dev_delete(s_mic_dev);
        s_mic_dev = NULL;
    }
    if (s_mic_codec_if) {
        audio_codec_delete_codec_if(s_mic_codec_if);
        s_mic_codec_if = NULL;
    }
    if (s_mic_ctrl_if) {
        audio_codec_delete_ctrl_if(s_mic_ctrl_if);
        s_mic_ctrl_if = NULL;
    }
}

/* Deletes what `fc_audio_start` created, in the order of the factory firmware's
 * `es8311_deinit()` and `i2s_channel_deinit()`. */
static void fc_audio_delete(void)
{
    fc_audio_microphones_stop();
    if (s_dev) {
        esp_codec_dev_close(s_dev);
        esp_codec_dev_delete(s_dev);
        s_dev = NULL;
    }
    if (s_codec_if) {
        audio_codec_delete_codec_if(s_codec_if);
        s_codec_if = NULL;
    }
    if (s_gpio_if) {
        audio_codec_delete_gpio_if(s_gpio_if);
        s_gpio_if = NULL;
    }
    if (s_ctrl_if) {
        audio_codec_delete_ctrl_if(s_ctrl_if);
        s_ctrl_if = NULL;
    }
    if (s_data_if) {
        audio_codec_delete_data_if(s_data_if);
        s_data_if = NULL;
    }
    if (s_tx) {
        i2s_channel_disable(s_tx);
        i2s_del_channel(s_tx);
        s_tx = NULL;
    }
    if (s_rx) {
        i2s_del_channel(s_rx);
        s_rx = NULL;
    }
}

/* One of the codec's registers, through the control interface (before the codec's driver is
 * made, which writes its registers). */
static esp_err_t fc_audio_read_register(uint8_t reg, uint8_t *value)
{
    int out = 0;
    int ret = s_ctrl_if->read_reg(s_ctrl_if, reg, 1, &out, 1);
    *value = (uint8_t)out;
    return ret == ESP_CODEC_DEV_OK ? ESP_OK : ret;
}

/*
 * The factory firmware's audio set-up, its DAC side (`app_main()`):
 *
 * - `audio_system_init(bus, I2S_NUM_0, …)`: the I2S channel (`i2s_channel_init()`: port 0,
 *   master, 6 DMA buffers of 256 frames), then the I2S data interface shared by its codecs;
 * - `es8311_init(AUDIO_CHANNELS_STEREO, ES8311_MODE_DAC)`: the transmit channel in standard
 *   (Philips) mode (`i2s_tx_init()`: MCLK 256 × the rate, 32-bit stereo slots, MCLK GPIO 2, BCLK 6,
 *   WS 4, data out 3) and enabled; the I2C control interface at the ES8311's address (0x18; the
 *   driver adds its device to the shared bus `bus` at 100 kHz, each transaction given up after
 *   100 ms), the GPIO interface, the ES8311's driver (DAC only, slave, MCLK used, no PA pin),
 *   the codec device, its output volume, then its opening at the rate (the I2S channel set to it,
 *   the ES8311's clock dividers set for MCLK = 256 × the rate, its DAC started and unmuted).
 *
 * Differences:
 * - `rate` is the Rust side's (24 kHz, the rate the voices decode at), where the factory firmware
 *   runs at 16 kHz;
 * - the receive channel, which the factory firmware always creates beside the transmit one
 *   (`i2s_new_channel(…, &tx_handle, &rx_handle)`) for its microphones' ADC, the ES7210, only
 *   when `microphones` asks for it: its DMA's buffers are as large (12 KB of internal RAM);
 * - the DMA's buffers are cleared once sent (`auto_clear_after_cb`): when nothing is written the
 *   codec receives silence, where the driver would send its last buffers again and again;
 * - the codec's identity (registers 0xFD–0xFF) is read before its driver writes it, so that a
 *   codec that does not answer is told from the rest; its registers are read back after.
 */
esp_err_t fc_audio_start(i2c_master_bus_handle_t bus, uint32_t rate, int volume, bool microphones,
                         int *step, fc_audio_info_t *info)
{
    esp_err_t ret;
    if (s_dev != NULL) {
        return ESP_ERR_INVALID_STATE;
    }
    memset(info, 0, sizeof(*info));

    *step = FC_AUDIO_STEP_CHANNEL;
    i2s_chan_config_t chan_cfg = I2S_CHANNEL_DEFAULT_CONFIG(FC_AUDIO_I2S_PORT, I2S_ROLE_MASTER);
    chan_cfg.dma_desc_num = FC_AUDIO_DMA_BUFFERS;
    chan_cfg.dma_frame_num = FC_AUDIO_DMA_FRAMES;
    chan_cfg.auto_clear_after_cb = true;
    ret = i2s_new_channel(&chan_cfg, &s_tx, microphones ? &s_rx : NULL);
    if (ret != ESP_OK) {
        goto err;
    }

    *step = FC_AUDIO_STEP_STD;
    i2s_std_config_t std_cfg = {
        .clk_cfg = I2S_STD_CLK_DEFAULT_CONFIG(rate),
        .slot_cfg = I2S_STD_PHILIPS_SLOT_DEFAULT_CONFIG(I2S_DATA_BIT_WIDTH_32BIT, I2S_SLOT_MODE_STEREO),
        .gpio_cfg = {
            .mclk = Pin_P4_I2S_MCLK_PIN,
            .bclk = Pin_P4_I2S_BCLK_PIN,
            .ws = Pin_P4_I2S_DATA_WS_PIN,
            .dout = Pin_P4_I2S_DATA_IN_PIN,
            .din = microphones ? Pin_P4_I2S_DATA_OUT_PIN : I2S_GPIO_UNUSED,
            .invert_flags = {
                .mclk_inv = false,
                .bclk_inv = false,
                .ws_inv = false,
            },
        },
    };
    ret = i2s_channel_init_std_mode(s_tx, &std_cfg);
    if (ret == ESP_OK && microphones) {
        ret = i2s_channel_init_std_mode(s_rx, &std_cfg);
    }
    if (ret != ESP_OK) {
        goto err;
    }

    *step = FC_AUDIO_STEP_ENABLE;
    ret = i2s_channel_enable(s_tx);
    if (ret != ESP_OK) {
        goto err;
    }

    *step = FC_AUDIO_STEP_DATA;
    audio_codec_i2s_cfg_t i2s_cfg;
    memset(&i2s_cfg, 0, sizeof(i2s_cfg));
    i2s_cfg.port = FC_AUDIO_I2S_PORT;
    i2s_cfg.tx_handle = s_tx;
    i2s_cfg.rx_handle = s_rx;
    s_data_if = audio_codec_new_i2s_data(&i2s_cfg);
    if (s_data_if == NULL) {
        ret = ESP_ERR_NO_MEM;
        goto err;
    }

    *step = FC_AUDIO_STEP_CONTROL;
    audio_codec_i2c_cfg_t i2c_cfg;
    memset(&i2c_cfg, 0, sizeof(i2c_cfg));
    i2c_cfg.addr = ES8311_CODEC_DEFAULT_ADDR;
    i2c_cfg.bus_handle = bus;
    s_ctrl_if = audio_codec_new_i2c_ctrl(&i2c_cfg);
    if (s_ctrl_if == NULL) {
        ret = ESP_FAIL;
        goto err;
    }

    *step = FC_AUDIO_STEP_IDENTITY;
    ret = fc_audio_read_register(0xFD, &info->chip_id[0]);
    if (ret == ESP_OK) {
        ret = fc_audio_read_register(0xFE, &info->chip_id[1]);
    }
    if (ret == ESP_OK) {
        ret = fc_audio_read_register(0xFF, &info->chip_version);
    }
    if (ret != ESP_OK) {
        ret = ESP_ERR_NOT_FOUND;
        goto err;
    }

    *step = FC_AUDIO_STEP_CODEC;
    s_gpio_if = audio_codec_new_gpio();
    if (s_gpio_if == NULL) {
        ret = ESP_ERR_NO_MEM;
        goto err;
    }
    es8311_codec_cfg_t es8311_cfg;
    memset(&es8311_cfg, 0, sizeof(es8311_cfg));
    es8311_cfg.codec_mode = ESP_CODEC_DEV_WORK_MODE_DAC;
    es8311_cfg.ctrl_if = s_ctrl_if;
    es8311_cfg.gpio_if = s_gpio_if;
    es8311_cfg.pa_pin = -1; /* `Pin_P4_I2S_PWR_EN`: GPIO_NUM_NC */
    es8311_cfg.use_mclk = true;
    es8311_cfg.pa_reverted = false;
    s_codec_if = es8311_codec_new(&es8311_cfg);
    if (s_codec_if == NULL) {
        ret = ESP_FAIL;
        goto err;
    }

    *step = FC_AUDIO_STEP_DEVICE;
    esp_codec_dev_cfg_t dev_cfg;
    memset(&dev_cfg, 0, sizeof(dev_cfg));
    dev_cfg.codec_if = s_codec_if;
    dev_cfg.data_if = s_data_if;
    dev_cfg.dev_type = ESP_CODEC_DEV_TYPE_OUT;
    s_dev = esp_codec_dev_new(&dev_cfg);
    if (s_dev == NULL) {
        ret = ESP_ERR_NO_MEM;
        goto err;
    }

    *step = FC_AUDIO_STEP_VOLUME;
    ret = esp_codec_dev_set_out_vol(s_dev, volume);
    if (ret != ESP_CODEC_DEV_OK) {
        goto err;
    }

    *step = FC_AUDIO_STEP_OPEN;
    esp_codec_dev_sample_info_t fs;
    memset(&fs, 0, sizeof(fs));
    fs.sample_rate = rate;
    fs.channel = FC_AUDIO_CHANNELS;
    fs.bits_per_sample = FC_AUDIO_BITS;
    ret = esp_codec_dev_open(s_dev, &fs);
    if (ret != ESP_CODEC_DEV_OK) {
        goto err;
    }

    info->rate = rate;
    info->mclk_hz = rate * FC_AUDIO_MCLK_MULTIPLE;
    info->bclk_hz = rate * FC_AUDIO_BITS * FC_AUDIO_CHANNELS;
    info->bits = FC_AUDIO_BITS;
    info->channels = FC_AUDIO_CHANNELS;
    info->dma_buffers = FC_AUDIO_DMA_BUFFERS;
    info->dma_frames = FC_AUDIO_DMA_FRAMES;
    info->volume = volume;
    info->mclk_pin = Pin_P4_I2S_MCLK_PIN;
    info->bclk_pin = Pin_P4_I2S_BCLK_PIN;
    info->ws_pin = Pin_P4_I2S_DATA_WS_PIN;
    info->dout_pin = Pin_P4_I2S_DATA_IN_PIN;
    info->address = ES8311_CODEC_DEFAULT_ADDR >> 1;
    for (int i = 0; i < FC_AUDIO_REGISTERS; i++) {
        int value = 0;
        info->register_numbers[i] = FC_AUDIO_REGISTER_LIST[i];
        if (esp_codec_dev_read_reg(s_dev, FC_AUDIO_REGISTER_LIST[i], &value) == ESP_CODEC_DEV_OK) {
            info->registers[i] = (uint8_t)value;
        }
    }
    return ESP_OK;

err:
    fc_audio_delete();
    return ret;
}

/*
 * Queues `bytes` of frames (32-bit samples, two a frame, left first) for the DAC
 * (`esp_codec_dev_write`, as the factory firmware's playback writes them): waits while the DMA's
 * buffers are full, one second at most (esp_codec_dev's I2S interface's wait). `frames` may be
 * changed (esp_codec_dev's software volume works in place; the ES8311's volume is its own).
 */
esp_err_t fc_audio_write(void *frames, size_t bytes)
{
    if (s_dev == NULL) {
        return ESP_ERR_INVALID_STATE;
    }
    return esp_codec_dev_write(s_dev, frames, (int)bytes);
}

/*
 * Switches the microphones on (`fc_audio_start` was asked for them): the ES7210 at 0x40 on `bus`,
 * a slave on the same I2S port, at the loudspeaker's rate, `gain` in dB (its driver knows 0 to
 * 37.5 by 3 dB steps).
 *
 * The factory firmware's `es7210_init(AUDIO_CHANNELS_STEREO, AUDIO_MIC_CHANNEL_ALL,
 * ES7210_TDM_ENABLED)` takes the four inputs of the chip, two 16-bit samples in each 32-bit slot;
 * its notes give MIC1 as the voice and MIC3 as what the loudspeaker plays (for an echo
 * canceller). Here MIC1 and MIC2 alone, without TDM: one in each slot, all the ADC's 24 bits.
 */
esp_err_t fc_audio_microphones_start(i2c_master_bus_handle_t bus, uint32_t rate, float gain)
{
    if (s_rx == NULL || s_data_if == NULL || s_mic_dev != NULL) {
        return ESP_ERR_INVALID_STATE;
    }
    esp_err_t ret = ESP_ERR_NO_MEM;
    audio_codec_i2c_cfg_t i2c_cfg;
    memset(&i2c_cfg, 0, sizeof(i2c_cfg));
    i2c_cfg.addr = ES7210_CODEC_DEFAULT_ADDR;
    i2c_cfg.bus_handle = bus;
    s_mic_ctrl_if = audio_codec_new_i2c_ctrl(&i2c_cfg);
    if (s_mic_ctrl_if == NULL) {
        goto err;
    }
    es7210_codec_cfg_t es7210_cfg;
    memset(&es7210_cfg, 0, sizeof(es7210_cfg));
    es7210_cfg.ctrl_if = s_mic_ctrl_if;
    es7210_cfg.mic_selected = ES7210_SEL_MIC1 | ES7210_SEL_MIC2;
    s_mic_codec_if = es7210_codec_new(&es7210_cfg);
    if (s_mic_codec_if == NULL) {
        /* It writes the chip's registers: the chip does not answer. */
        ret = ESP_ERR_NOT_FOUND;
        goto err;
    }
    esp_codec_dev_cfg_t dev_cfg;
    memset(&dev_cfg, 0, sizeof(dev_cfg));
    dev_cfg.codec_if = s_mic_codec_if;
    dev_cfg.data_if = s_data_if;
    dev_cfg.dev_type = ESP_CODEC_DEV_TYPE_IN;
    s_mic_dev = esp_codec_dev_new(&dev_cfg);
    if (s_mic_dev == NULL) {
        goto err;
    }
    esp_codec_dev_sample_info_t fs;
    memset(&fs, 0, sizeof(fs));
    fs.sample_rate = rate;
    fs.channel = FC_AUDIO_CHANNELS;
    fs.bits_per_sample = FC_AUDIO_BITS;
    ret = esp_codec_dev_open(s_mic_dev, &fs);
    if (ret == ESP_CODEC_DEV_OK) {
        ret = esp_codec_dev_set_in_gain(s_mic_dev, gain);
    }
    if (ret != ESP_CODEC_DEV_OK) {
        goto err;
    }
    return ESP_OK;

err:
    fc_audio_microphones_stop();
    return ret;
}

/* Reads `bytes` of frames (32-bit samples, MIC1 then MIC2) from the microphones, waiting for
 * them. */
esp_err_t fc_audio_read(void *frames, size_t bytes)
{
    if (s_mic_dev == NULL) {
        return ESP_ERR_INVALID_STATE;
    }
    return esp_codec_dev_read(s_mic_dev, frames, (int)bytes);
}
