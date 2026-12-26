# What a crash leaves for the next start (src/crash.rs, #278): memory that a reset keeps, and the
# faults that ESP-IDF's panic handler ends. build.rs wraps esp_panic_handler at the link: ESP-IDF
# has no hook there.
idf_component_register(
    SRCS "crash.c"
    INCLUDE_DIRS "."
    PRIV_REQUIRES esp_system freertos
)
