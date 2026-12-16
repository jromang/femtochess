# FemtoChess's thin C interface to Espressif's USB host stack (shim.c), for the e-boards on the
# CoreP4X's USB-A host port: the USB host library on the high-speed controller, as M5Stack's
# factory firmware installs it, and the class and chip drivers of Espressif's registry
# (idf_component.yml, Apache-2.0).
idf_component_register(
    SRCS
        "shim.c"
    PRIV_REQUIRES
        efuse
        freertos
        espressif__usb
        espressif__usb_host_cdc_acm
        espressif__usb_host_cp210x_vcp
        espressif__usb_host_ch34x_vcp
        espressif__usb_host_ftdi_vcp
        espressif__usb_host_hid
)
