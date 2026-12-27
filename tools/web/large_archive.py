"""Exercise the browser's ZIP reader under a small JS heap with synthetic data only."""

import hashlib
import tempfile
import zipfile
import zlib
from pathlib import Path

from playwright.sync_api import sync_playwright
from web_fixture import fixture


def check() -> None:
    chip = b"synthetic test data"
    known = {
        "size": len(chip),
        "sha256": hashlib.sha256(chip).hexdigest(),
        "crc32": f"{zlib.crc32(chip):08x}",
    }
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "collection.zip"
        with zipfile.ZipFile(path, "w") as outer, outer.open("machine.zip", "w") as stream:
            with zipfile.ZipFile(stream, "w") as inner:
                with inner.open("padding.bin", "w") as padding:
                    block = bytes(1024 * 1024)
                    for _ in range(192):
                        padding.write(block)
                inner.writestr("chip.bin", chip, compress_type=zipfile.ZIP_DEFLATED)
        with sync_playwright() as driver, fixture() as address:
            browser = driver.chromium.launch(args=["--js-flags=--max-old-space-size=64"])
            try:
                page = browser.new_page(is_mobile=True, viewport={"width": 390, "height": 844})
                page.goto(address)
                page.evaluate("""() => {
                    const picker = document.createElement('input');
                    picker.type = 'file';
                    picker.id = 'archive';
                    document.body.append(picker);
                }""")
                page.locator("#archive").set_input_files(path)
                result = page.evaluate(
                    """async known => {
                    const {scanRoms} = await import('/roms.js');
                    const file = document.querySelector('#archive').files[0];
                    let largest = 0;
                    const read = Blob.prototype.arrayBuffer;
                    Blob.prototype.arrayBuffer = function () {
                        largest = Math.max(largest, this.size);
                        return read.call(this);
                    };
                    const before = performance.now();
                    const found = await scanRoms(file, [known]);
                    return {bytes:file.size, largest, ms:performance.now()-before,
                        chips:found.map(c => c.rom.sha256)};
                }""",
                    known,
                )
                print(result["bytes"], result["largest"], round(result["ms"]))
                assert result["chips"] == [known["sha256"]]
                assert 0 < result["largest"] <= 256 * 1024
            finally:
                browser.close()


if __name__ == "__main__":
    check()
