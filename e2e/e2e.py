"""End-to-end check of the built app against a simulated keyboard. Usage: python3 e2e.py <dist-url> <fixtures.json> <outdir>"""
import json
import sys
from playwright.sync_api import sync_playwright

url, fixtures, out = sys.argv[1:4]
fx = json.load(open(fixtures))
script = (open(__file__.replace('e2e.py', 'fake_serial.js')).read()
          .replace('__FACTORY_CRCS__', json.dumps(fx['crcs']))
          .replace('__LIGHTING__', json.dumps([list(bytes.fromhex(h)) for h in fx['lighting']]))
          .replace('__GLOBALS__', json.dumps(list(bytes.fromhex(fx['globals'])))))

with sync_playwright() as p:
    browser = p.chromium.launch(executable_path='/usr/bin/google-chrome', headless=True)
    page = browser.new_page(viewport={'width': 1400, 'height': 1250})
    errors = []
    page.on('console', lambda m: errors.append(m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: errors.append(str(e)))
    page.on('dialog', lambda d: d.accept())
    page.add_init_script(script)
    page.goto(url)
    page.wait_for_selector('text=Connect the keyboard')
    page.screenshot(path=f'{out}/1-disconnected.png')

    page.click('button:has-text("Connect keyboard")')
    page.wait_for_selector('h2:has-text("Listening only")')
    page.wait_for_timeout(500)
    kb = page.evaluate('window.__kb')
    assert kb['writes'] == 0, f'listen mode wrote to the keyboard: {kb}'
    assert page.is_disabled('button:has-text("Start syncing")'), 'syncing possible without a profile'
    print('listen: firmware shown =', page.inner_text('dl.facts dd:nth-of-type(2)').strip(), '| writes =', kb['writes'])

    page.click('button:has-text("Use factory defaults")')
    assert page.is_disabled('button:has-text("Start syncing")'), 'factory profile needs explicit consent'
    page.check('.consent input')
    page.click('button:has-text("Start syncing")')
    page.wait_for_selector('h2:has-text("Syncing")')
    page.wait_for_timeout(800)
    kb = page.evaluate('window.__kb')
    assert kb['hellos'] > 5 and kb['mismatches'] == 0, kb
    assert kb['pulls'] == 0, f'matching profile must not be downloaded: {kb["pulls"]}'
    print('sync: hellos =', kb['hellos'], '| mismatches =', kb['mismatches'], '| pulls =', kb['pulls'])

    # Edit actuation on WASD with the Fast preset and check what the keyboard downloads.
    page.click('button:has-text("WASD")')
    page.click('button:has-text("Fast")')
    page.click('button:has-text("Apply to 4 selected keys")')
    page.wait_for_timeout(3500)
    kb = page.evaluate('window.__kb')
    assert kb['pulls'] == 84, f'expected one layer (84 records), got {kb["pulls"]}'
    rec = kb['records']['0:47']
    init, press, release = rec[2], rec[3] | rec[4] << 8, rec[5] | rec[6] << 8
    assert (init, press, release) == (0, 20, 20), (init, press, release)
    untouched = kb['records']['0:0']
    assert (untouched[3] | untouched[4] << 8) == 200
    print('edit: pulls =', kb['pulls'], '| key A init/press/release =', init, press, release)

    # Lighting: change the effect on the layer shown.
    page.click('button[role=tab]:has-text("Lighting")')
    page.select_option('select >> nth=0', '2')
    page.wait_for_timeout(300)
    kb = page.evaluate('window.__kb')
    assert kb['lightingWrites'] == 6, kb['lightingWrites']
    print('lighting: packets written =', kb['lightingWrites'])
    page.click('button[role=tab]:has-text("Actuation")')
    page.evaluate('window.__kbPress = true')
    page.wait_for_timeout(600)
    page.screenshot(path=f'{out}/2-syncing.png')

    # The keyboard suddenly reports another firmware: the app must go silent, not echo it.
    hellos = page.evaluate('window.__kb.hellos')
    page.evaluate('window.__port.fw = [2, 5, 9]')
    page.wait_for_selector('text=Syncing stopped')
    page.wait_for_timeout(400)
    kb = page.evaluate('window.__kb')
    assert kb['mismatches'] == 0, kb
    assert kb['hellos'] - hellos <= 1, 'kept answering after the identity changed'
    print('identity change: mismatches =', kb['mismatches'], '| extra hellos =', kb['hellos'] - hellos)
    page.screenshot(path=f'{out}/3-halted.png')

    # Reload: the profile is restored from storage with the edit in it.
    page.reload()
    page.wait_for_selector('text=Connect the keyboard')
    assert page.inner_text('.fact').strip() == 'Factory defaults.'
    print('reload: profile restored =', page.inner_text('.fact').strip())
    print('console errors:', errors)
    assert not errors
    browser.close()
print('E2E OK')
