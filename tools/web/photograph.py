"""Import a local JPEG, correcting uncertain squares before leaving the editor."""

from playwright.sync_api import Browser, expect, sync_playwright
from web_fixture import fixture


def photograph(browser: Browser) -> None:
    with fixture("practice") as (address, _board):
        page = browser.new_page(locale="en-US", viewport={"width": 390, "height": 844})
        page.set_default_timeout(10000)
        writes = []
        try:
            page.goto(address)
            page.get_by_role("button", name="Analyse", exact=True).first.click()
            field = page.get_by_placeholder("FEN")
            expect(field).to_be_visible()
            original = field.input_value()
            page.get_by_role("button", name="Import a diagram").click()
            dialog = page.get_by_role("dialog")
            files = dialog.locator("input[type=file]")
            page.on("request", lambda r: writes.append(r.method) if r.method != "GET" else None)
            files.set_input_files({"name": "bad.jpg", "mimeType": "image/jpeg", "buffer": b"bad"})
            expect(dialog.get_by_role("alert")).to_be_visible()
            await_image = """async (input,fen) => {
              const {tile} = await import('/board.js');
              const {squares} = await import('/position.js');
              const sprite = new Image();
              sprite.src = '/pieces.svg';
              await sprite.decode();
              const canvas = document.createElement('canvas');
              canvas.width=canvas.height=720;
              const ctx=canvas.getContext('2d');
              ctx.fillStyle='#eee';
              ctx.fillRect(0,0,720,720);
              [...squares(fen)].forEach((piece,i)=>{
                const x=40+i%8*80,y=40+Math.floor(i/8)*80;
                ctx.fillStyle=(i+Math.floor(i/8))%2?'#aaa':'#fff';
                ctx.fillRect(x,y,80,80);
                if(piece===' ')return;
                const [col,row]=tile(piece);
                ctx.drawImage(sprite,col*100,row*100,100,100,x,y,80,80);
              });
              // A faint mark on g6 should prompt review, even though no piece fits.
              ctx.fillStyle = '#e5e5e5';
              ctx.fillRect(544,224,32,32);
              const blob=await new Promise(resolve=>canvas.toBlob(resolve,'image/jpeg',0.85));
              const data=new DataTransfer();
              data.items.add(new File([blob],'board.jpg',{type:blob.type}));
              input.files=data.files;
              input.dispatchEvent(new Event('change'));
            }"""
            files.evaluate(await_image, original)
            canvas = dialog.locator("canvas")
            expect(canvas).to_be_visible()
            canvas.evaluate("""c=>{
               const r = c.getBoundingClientRect();
               for(const [x,y] of [[40,40],[680,40],[680,680],[40,680]]){
                 c.dispatchEvent(new MouseEvent('click',{clientX:r.left+x*r.width/720,clientY:r.top+y*r.height/720}));
               }
            }""")
            dialog.get_by_role("button", name="Preview").click()
            result = dialog.locator(".photo-result .square")
            expect(result).to_have_count(64)
            actual = result.evaluate_all("cells=>cells.map(c=>c.dataset.piece).join('')")
            expected = page.evaluate(
                "async fen => (await import('/position.js')).squares(fen)", original
            )
            assert actual == expected, (actual, expected)
            expect(dialog.locator('[data-square="g6"].selected')).to_have_count(1)
            assert field.input_value() == original
            assert page.evaluate("document.body.scrollWidth <= innerWidth")
            dialog.get_by_role("button", name="Flip", exact=False).click()
            expect(result.first).to_have_attribute("data-square", "h1")
            expect(dialog.locator('[data-square="b3"].selected')).to_have_count(1)
            dialog.locator('[data-square="b3"]').click()
            dialog.locator("select").select_option("N")
            dialog.get_by_role("button", name="Confirm square").click()
            expect(dialog.locator('[data-square="b3"].selected')).to_have_count(0)
            dialog.get_by_role("button", name="Open editor").click()
            expect(page.locator('#board [data-square="b3"]')).to_have_attribute("data-piece", "N")
            assert field.input_value().endswith(" w - - 0 1")
            assert not writes
        finally:
            page.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            photograph(browser)
        finally:
            browser.close()
