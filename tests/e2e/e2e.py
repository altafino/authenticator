"""End-to-end tests for the account list, pins and ordering.

Run through tests/e2e/run.sh (sets up an isolated environment). Drives the real
app via WebKitWebDriver; codes are checked against oathtool.

Regression cases (behaviour that must not change): codes match oathtool, click
copies, HOTP advances on copy, codes can be selected and copied (Ctrl+C, right-click menu), copies paste in every
offered format, a wobbly click still copies, multi-term search, empty state, lock hides codes.
Feature cases: pin (button, Ctrl+D), Alt+Up/Down incl. bounds, drag within a
group, group drag with edge auto-scroll, save failure reverts, persistence
across restart.
"""
import base64
import json
import os
import sqlite3
import struct
import subprocess
import time
import urllib.request
import zlib

WD = os.environ["E2E_WD"]
BIN = os.environ["E2E_BIN"]
WORK = os.environ["E2E_WORK"]
SETTINGS_DIR = os.path.join(os.environ["XDG_CONFIG_HOME"], "com.altafino.authenticator")

SECRETS = {
    ("Alpha", "a1"): "JBSWY3DPEHPK3PXP",
    ("Alpha", "a2"): "GEZDGNBVGY3TQOJQ",
    ("Alpha", "a3"): "MFRGGZDFMZTWQ2LK",
    ("Beta", "b1"): "KRSXG5CTMVRXEZLU",
    ("Gamma", "g1"): "ONSWG4TFOQYTEMZU",
    ("Delta", "d1"): "NBSWY3DPO5XXE3DE",
    ("Epsilon", "e1"): "GE2DINJWG44DSMBR",
    ("Zeta", "z1"): "MZXW6YTBOI2DCMZT",
}
HOTP = ("Counter Co", "bob", "BASE32SECRET3232")


def req(method, path, body=None):
    data = json.dumps(body).encode() if body is not None else None
    r = urllib.request.Request(WD + path, data=data, method=method, headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(r, timeout=60) as resp:
        return json.loads(resp.read())["value"]


class App:
    def __init__(self):
        caps = {"capabilities": {"alwaysMatch": {"webkitgtk:browserOptions": {"binary": BIN, "args": ["--automation"]}}}}
        self.s = "/session/" + req("POST", "/session", caps)["sessionId"]

    def close(self):
        try:
            req("DELETE", self.s)
        except Exception:
            pass

    def js(self, script, *args):
        return req("POST", self.s + "/execute/sync", {"script": script, "args": list(args)})

    def text(self):
        return self.js("return document.body.innerText")

    def wait(self, cond, what, timeout=20):
        end = time.time() + timeout
        while time.time() < end:
            if cond():
                return
            time.sleep(0.2)
        self.shot("fail")
        raise AssertionError(f"timeout waiting for {what}; page:\n{self.text()}")

    def wait_text(self, t, timeout=20):
        self.wait(lambda: t in self.text(), repr(t), timeout)

    def click_text(self, t):
        ok = self.js(
            "const t=arguments[0];const b=[...document.querySelectorAll('button')].find(b=>b.innerText.trim()===t&&!b.disabled)"
            "||[...document.querySelectorAll('button')].find(b=>b.innerText.includes(t)&&!b.disabled);if(b){b.click();return true}return false",
            t,
        )
        assert ok, f"button {t!r} not found/enabled"
        time.sleep(0.3)

    def set_value(self, sel, v):
        self.js(
            "const el=document.querySelector(arguments[0]);el.value=arguments[1];"
            "el.dispatchEvent(new Event('input',{bubbles:true}));el.dispatchEvent(new Event('change',{bubbles:true}))",
            sel,
            v,
        )

    def shot(self, name):
        try:
            png = base64.b64decode(req("GET", self.s + "/screenshot"))
            open(os.path.join(WORK, "shots", f"{name}.png"), "wb").write(png)
        except Exception:
            pass

    def sections(self):
        """{'pinned': [labels], 'groups': [[provider, [names]]]} as rendered."""
        return self.js(
            """
            const names = (root) => [...root.querySelectorAll('[data-account-id] .name')].map(n => n.innerText.trim());
            const p = document.querySelector('.group.pinned');
            return {
              pinned: p ? names(p) : [],
              groups: [...document.querySelectorAll('[data-group]')].map(g =>
                [g.querySelector('[data-group-header]').innerText.trim(), names(g)]),
            };"""
        )

    def row_id(self, label):
        return self.js(
            "return Number([...document.querySelectorAll('[data-account-id]')].find(r=>r.querySelector('.name').innerText.trim()===arguments[0]).dataset.accountId)",
            label,
        )

    def focus_row(self, label):
        self.js(f"document.querySelector('[data-account-id=\"{self.row_id(label)}\"] .main').focus()")

    def key(self, key, ctrl=False, alt=False):
        self.js(
            "window.dispatchEvent(new KeyboardEvent('keydown',{key:arguments[0],ctrlKey:arguments[1],altKey:arguments[2],bubbles:true}))",
            key,
            ctrl,
            alt,
        )
        time.sleep(0.6)

    def pointer(self, x, y, actions):
        """Real pointer input (not synthetic events), so the engine does its own hit-testing and selection."""
        req("POST", self.s + "/actions", {"actions": [{
            "type": "pointer", "id": "mouse", "parameters": {"pointerType": "mouse"},
            "actions": [{"type": "pointerMove", "duration": 0, "x": int(x), "y": int(y)}, *actions],
        }]})
        time.sleep(0.4)

    def ctrl(self, key):
        req("POST", self.s + "/actions", {"actions": [{"type": "key", "id": "kbd", "actions": [
            {"type": "keyDown", "value": "\ue009"}, {"type": "keyDown", "value": key},
            {"type": "keyUp", "value": key}, {"type": "keyUp", "value": "\ue009"},
        ]}]})
        time.sleep(0.4)

    def clipboard(self):
        """What the system clipboard holds: paste it into the search field with a real Ctrl+V."""
        self.js("const i=document.querySelector('input[type=search]');i.focus();i.select()")
        self.ctrl("v")
        got = self.js("return document.querySelector('input[type=search]').value")
        self.set_value("input[type=search]", "")
        time.sleep(0.3)
        return got

    def clipboard_formats(self):
        """What other programs get: {format: text} for every text format on offer. Each program picks its own."""
        read = lambda t: subprocess.run(["xclip", "-o", "-selection", "clipboard", "-t", t], capture_output=True, text=True, timeout=10).stdout
        return {t: read(t) for t in read("TARGETS").split() if t.startswith("text/plain") or t in ("UTF8_STRING", "STRING", "TEXT")}

    def code_box(self, label):
        """Client rect of the code text: [left, top, right, bottom]."""
        return self.js(
            "const c=document.querySelector(`[data-account-id=\"${arguments[0]}\"] .code`);c.scrollIntoView({block:'center'});"
            "const g=document.createRange();g.selectNodeContents(c);const r=g.getBoundingClientRect();return [r.left,r.top,r.right,r.bottom]",
            self.row_id(label),
        )

    def code_of(self, label):
        return self.js(
            "const r=[...document.querySelectorAll('[data-account-id]')].find(r=>r.querySelector('.name').innerText.trim()===arguments[0]);"
            "const c=r&&r.querySelector('.code');return c?c.innerText.replace(/\\s/g,''):null",
            label,
        )

    def drag(self, handle_js, target_y_js, hold=0.0):
        """Synthesize a pointer drag from a handle to a viewport y."""
        # The real pointer rests where the last test left it, and WebKit reports it again when the
        # layout under it changes. Keep that out of the synthetic drag.
        self.js(
            f"""
            window.__quiet = e => {{ if (e.isTrusted) e.stopImmediatePropagation(); }};
            window.addEventListener('pointermove', window.__quiet, true);
            const h = {handle_js};
            h.scrollIntoView({{block: 'center'}});
            const r = h.getBoundingClientRect();
            const x = r.left + r.width / 2, y = r.top + r.height / 2;
            h.dispatchEvent(new PointerEvent('pointerdown', {{bubbles: true, cancelable: true, clientX: x, clientY: y, button: 0, pointerId: 7, isPrimary: true}}));
            window.__dragX = x;
            window.dispatchEvent(new PointerEvent('pointermove', {{clientX: x, clientY: y + 3, pointerId: 7}}));
            window.dispatchEvent(new PointerEvent('pointermove', {{clientX: x, clientY: {target_y_js}, pointerId: 7}}));"""
        )
        time.sleep(hold or 0.3)
        self.js(f"window.dispatchEvent(new PointerEvent('pointerup', {{clientX: window.__dragX, clientY: {target_y_js}, pointerId: 7}}));window.removeEventListener('pointermove', window.__quiet, true)")
        time.sleep(0.8)


def oath(secret, *extra):
    return subprocess.check_output(["oathtool", "-b", *extra, secret], text=True).strip()


def check(cond, msg):
    if not cond:
        raise AssertionError(msg)
    print("  ok:", msg)


def uri(issuer, name, secret, hotp=False):
    q = issuer.replace(" ", "%20")
    kind = "hotp" if hotp else "totp"
    extra = "&counter=0" if hotp else ""
    return f"otpauth://{kind}/{q}:{name}?secret={secret}&issuer={q}{extra}"


def first_run(app):
    print("onboarding + empty state")
    app.wait_text("Welcome to Authenticator")
    app.click_text("Create a new database at the default location")
    app.wait_text("2. Bring your secrets")
    app.js("const c=[...document.querySelectorAll('input[type=checkbox]')].pop(); if(c&&!c.checked){c.click()}")
    app.click_text("Continue")
    app.wait_text("No accounts yet")
    check("Add account" in app.text(), "empty state shows Add account / Import")

    print("import")
    app.click_text("Import")
    app.wait(lambda: app.js("return !!document.querySelector('textarea')"), "import textarea")
    lines = [uri(i, n, s) for (i, n), s in SECRETS.items()] + [uri(HOTP[0], HOTP[1], HOTP[2], hotp=True)]
    app.set_value("textarea", "\n".join(lines))
    app.click_text("Import pasted text")
    app.wait_text("Import result")
    app.click_text("Close")
    app.wait(lambda: len(app.sections()["groups"]) == 7, "7 provider groups")


def regression(app):
    print("regression: codes, copy, HOTP, search")
    time.sleep(1.2)
    s = app.sections()
    check([g[0] for g in s["groups"]] == ["Alpha", "Beta", "Counter Co", "Delta", "Epsilon", "Gamma", "Zeta"], "groups A–Z")
    check(s["groups"][0][1] == ["a1", "a2", "a3"], "accounts A–Z inside a group")
    check(s["pinned"] == [], "no Pinned section before the first pin")
    for (issuer, name), secret in list(SECRETS.items())[:3]:
        got = app.code_of(name)
        exp = oath(secret, "--totp")
        # A code may roll over between reading and computing; allow the previous/next period.
        check(got in {exp, oath(secret, "--totp", "-N", "now - 30 seconds"), oath(secret, "--totp", "-N", "now + 30 seconds")}, f"{issuer}/{name} TOTP matches oathtool")
    check(app.code_of("bob") == oath(HOTP[2], "-c", "0"), "HOTP c=0 matches oathtool")
    app.js("document.querySelector('[data-account-id=\"%d\"] .main').click()" % app.row_id("bob"))
    app.wait_text("Code copied")
    app.wait(lambda: app.code_of("bob") == oath(HOTP[2], "-c", "1"), "HOTP advanced to c=1 after copy")
    print("  ok: copy toast shown and HOTP advanced")

    app.set_value("input[type=search]", "alpha a2")
    time.sleep(0.4)
    s = app.sections()
    check(s["groups"] == [["Alpha", ["a2"]]], "multi-term search: every term must match")
    check(app.js("return document.querySelectorAll('[data-group] .handle, [data-account-id] .handle').length") == 0, "no drag handles while searching (D6)")
    app.set_value("input[type=search]", "nothing-matches-this")
    time.sleep(0.4)
    check("No results" in app.text(), "no-results message")
    app.set_value("input[type=search]", "")
    time.sleep(0.4)


DOWN, UP = {"type": "pointerDown", "button": 0}, {"type": "pointerUp", "button": 0}
RDOWN, RUP = {"type": "pointerDown", "button": 2}, {"type": "pointerUp", "button": 2}


def fresh_period():
    """Wait until a TOTP code has time left, so it can't roll over mid-test."""
    left = 30 - time.time() % 30
    if left < 12:
        time.sleep(left + 1)


def select_and_copy(app):
    print("select a code, Ctrl+C, right-click menu")
    selected = lambda: app.js("return getSelection().toString().replace(/\\s/g, '')")
    toasted = lambda: "Code copied" in app.text()

    def click_menu(scope=""):
        x, y = app.js(f"const r=document.querySelector('{scope} .menu [role=menuitem]').getBoundingClientRect();return [r.left+r.width/2,r.top+r.height/2]")
        app.pointer(x, y, [DOWN, UP])

    app.wait(lambda: not toasted(), "earlier toast gone")
    fresh_period()
    x0, y0, x1, y1 = app.code_box("a1")
    x, y = (x0 + x1) / 2, (y0 + y1) / 2
    code = app.code_of("a1")
    app.pointer(x0 + 1, y, [DOWN, {"type": "pointerMove", "duration": 200, "x": int(x1 + 4), "y": int(y)}, UP])
    time.sleep(0.6)  # the countdown re-renders the row; the selection has to survive it
    check(selected() == code, "dragging over a code selects it")
    check(not toasted(), "drag-select does not copy by itself")
    app.ctrl("c")
    check(app.clipboard() == code, "Ctrl+C copies the selected code without the space")

    fresh_period()
    code = app.code_of("a2")
    bx = app.code_box("a2")
    app.pointer((bx[0] + bx[2]) / 2, (bx[1] + bx[3]) / 2, [DOWN, UP])
    check(app.clipboard() == code, "one click on a code still copies it")

    fresh_period()
    code = app.code_of("b1")
    bx = app.code_box("b1")
    app.pointer(bx[2] + 40, (bx[1] + bx[3]) / 2, [DOWN, UP])
    check(app.clipboard() == code, "a click on the empty space beside a code copies it")

    fresh_period()
    code = app.code_of("a1")
    app.focus_row("a1")
    app.ctrl("c")
    check(app.clipboard() == code, "Ctrl+C with nothing selected copies the focused account's code")

    fresh_period()
    code = app.code_of("a3")
    bx = app.code_box("a3")
    app.pointer((bx[0] + bx[2]) / 2, (bx[1] + bx[3]) / 2, [RDOWN, RUP])
    check(app.js("return document.querySelector('.menu')?.innerText.trim()") == "Copy code", "right-click opens the menu")
    app.shot("code-menu")
    click_menu()
    check(app.js("return document.querySelector('.menu')") is None, "menu closes after copying")
    check(app.clipboard() == code, "menu item copies the code")

    before = app.code_of("bob")
    n = next(i for i in range(10) if oath(HOTP[2], "-c", str(i)) == before)
    bx = app.code_box("bob")
    app.pointer((bx[0] + bx[2]) / 2, (bx[1] + bx[3]) / 2, [DOWN, UP, DOWN, UP])
    time.sleep(0.6)
    check(app.code_of("bob") == oath(HOTP[2], "-c", str(n + 1)), "double-click advances HOTP once, not twice")

    # In Account Details the menu has to work inside the modal dialog.
    app.js("document.querySelector(`[data-account-id=\"${arguments[0]}\"] button[aria-label^=Details]`).click()", app.row_id("bob"))
    time.sleep(0.5)
    code = app.code_of("bob")
    dx, dy = app.js("const r=document.querySelector('dialog .code').getBoundingClientRect();return [r.left+20,r.top+r.height/2]")
    app.pointer(dx, dy, [RDOWN, RUP])
    app.shot("details-menu")
    click_menu("dialog")
    time.sleep(0.6)
    check(app.js("return document.querySelector('dialog input[type=number]').value") == str(n + 2), "details show the advanced counter")
    app.js("document.querySelector('dialog button[aria-label=Close]').click()")
    time.sleep(0.5)
    check(app.clipboard() == code, "menu copies in Account Details")


def paste_elsewhere(app):
    """A copy only counts if every format it offers can be pasted. Reading one default format hid a real bug."""
    print("paste into other programs")

    def pasteable(text, msg):
        got = app.clipboard_formats()
        check(got and all(v == text for v in got.values()), f"{msg} (got {got})" if set(got.values()) != {text} else msg)

    fresh_period()
    bx = app.code_box("a2")
    app.pointer((bx[0] + bx[2]) / 2, (bx[1] + bx[3]) / 2, [DOWN, UP])
    pasteable(app.code_of("a2"), "a clicked code pastes in every offered format")

    app.focus_row("a1")
    app.ctrl("c")
    pasteable(app.code_of("a1"), "so does Ctrl+C on the focused account")

    bx = app.code_box("b1")
    y = (bx[1] + bx[3]) / 2
    app.pointer(bx[0] + 1, y, [DOWN, {"type": "pointerMove", "duration": 200, "x": int(bx[2] + 4), "y": int(y)}, UP])
    app.ctrl("c")
    pasteable(app.code_of("b1"), "so does Ctrl+C on a selected code")

    app.js("document.querySelector(`[data-account-id=\"${arguments[0]}\"] button[aria-label^=Details]`).click()", app.row_id("a1"))
    app.wait_text("Show QR code and secret")
    app.click_text("Show QR code and secret")
    app.wait_text("Copy secret")
    app.click_text("Copy secret")
    pasteable(SECRETS[("Alpha", "a1")], "so does a copied secret")
    app.js("document.querySelector('dialog button[aria-label=Close]').click()")
    time.sleep(0.5)


def wobbly_click(app):
    """A hand moves a little while clicking. Crossing the middle of a digit selects it, but it is still a click."""
    print("a click that wobbles")
    app.wait(lambda: "copied" not in app.text(), "earlier toast gone")
    fresh_period()
    code = app.code_of("a3")
    app.code_box("a3")  # scrolls it into view
    x, y = app.js(
        "const n=document.querySelector(`[data-account-id=\"${arguments[0]}\"] .code`).firstChild;const g=document.createRange();"
        "g.setStart(n,1);g.setEnd(n,2);const r=g.getBoundingClientRect();return [r.left+r.width/2,r.top+r.height/2]",
        app.row_id("a3"),
    )
    app.pointer(x - 2, y, [DOWN, {"type": "pointerMove", "duration": 50, "x": int(x - 2) + 4, "y": int(y)}, UP])
    check(app.js("return getSelection().toString()") == "", "no stray digit stays selected")
    check("Code copied" in app.text() and app.clipboard() == code, "a click that moves 4 px still copies the code")


def pins_and_keyboard(app):
    print("pins")
    app.js("document.querySelector('[data-account-id=\"%d\"] .pin').click()" % app.row_id("a2"))
    app.wait(lambda: app.sections()["pinned"] == ["Alpha · a2"], "a2 pinned")
    s = app.sections()
    check(s["groups"][0] == ["Alpha", ["a1", "a3"]], "pinned account moved out of its group")
    app.focus_row("b1")
    app.key("d", ctrl=True)
    app.wait(lambda: app.sections()["pinned"] == ["Alpha · a2", "Beta · b1"], "Ctrl+D pins the focused row")
    check("Beta" not in [g[0] for g in app.sections()["groups"]], "all-pinned group is hidden")

    print("Alt+Up/Down")
    app.focus_row("Beta · b1")
    app.key("ArrowUp", alt=True)
    check(app.sections()["pinned"] == ["Beta · b1", "Alpha · a2"], "Alt+Up moves a pinned row")
    app.focus_row("Beta · b1")
    app.key("ArrowUp", alt=True)
    check(app.sections()["pinned"] == ["Beta · b1", "Alpha · a2"], "Alt+Up at the top does nothing")
    app.focus_row("a3")
    app.key("ArrowDown", alt=True)
    check(app.sections()["groups"][0][1] == ["a1", "a3"], "Alt+Down at the bottom does nothing")
    app.focus_row("a3")
    app.key("ArrowUp", alt=True)
    check(app.sections()["groups"][0][1] == ["a3", "a1"], "Alt+Up inside a group")
    check("moved to position 1 of 2 in Alpha" in app.js("return document.querySelector('[aria-live]').innerText"), "live region announces the move")


def dragging(app):
    print("drag a row")
    # Unpin a2 first: it must return to its old slot (E11): a3, a2?, a1 -> saved order was a1,a2,a3 then a3 moved up past a1.
    app.js("document.querySelector('[data-account-id=\"%d\"] .pin').click()" % app.row_id("Alpha · a2"))
    app.wait(lambda: app.sections()["pinned"] == ["Beta · b1"], "a2 unpinned")
    order = app.sections()["groups"][0][1]
    check(order == ["a3", "a2", "a1"], f"unpinned a2 returns to its slot (got {order})")
    a1 = app.row_id("a1")
    app.drag(
        f"document.querySelector('[data-account-id=\"{a1}\"] .handle')",
        f"document.querySelector('[data-account-id=\"{app.row_id('a3')}\"]').getBoundingClientRect().top + 2",
    )
    check(app.sections()["groups"][0][1] == ["a1", "a3", "a2"], "drag moves a row to the top of its group")

    print("drag a group header with edge auto-scroll")
    req("POST", app.s + "/window/rect", {"width": 420, "height": 380})
    time.sleep(0.6)
    app.drag(
        "document.querySelector('[data-group]:last-child [data-group-header] .handle')",
        "document.querySelector('main').getBoundingClientRect().top + 4",
        hold=2.5,
    )
    groups = [g[0] for g in app.sections()["groups"]]
    check(groups[0] == "Zeta", f"last group dragged to the top via auto-scroll (got {groups})")
    req("POST", app.s + "/window/rect", {"width": 480, "height": 760})


def save_failure(app):
    print("save failure reverts (D9)")
    alpha = lambda: dict(app.sections()["groups"])["Alpha"]
    before = alpha()
    os.chmod(SETTINGS_DIR, 0o500)
    try:
        app.focus_row(before[1])
        app.key("ArrowUp", alt=True)
        app.wait_text("Couldn't save order")
        check(alpha() == before, "order reverted after failed save")
    finally:
        os.chmod(SETTINGS_DIR, 0o700)


def about(app):
    print("about dialog")
    app.click_text("☰")
    app.click_text("About")
    app.wait_text("Check for updates")
    app.wait_text("Development build")  # the e2e binary runs from target/debug
    t = app.text()
    version = json.load(open(os.path.join(os.path.dirname(__file__), "..", "..", "src-tauri", "tauri.conf.json")))["version"]
    check(f"Version {version}" in t and "altafino" in t and "Source code" in t, "About shows version, author and links")
    app.shot("about")
    # The check talks to GitHub; any clear outcome passes, so a flaky network can't fail the suite.
    app.click_text("Check for updates")
    app.wait(
        lambda: any(s in app.text() for s in ("latest version", "is available", "Couldn't check for updates")),
        "update check outcome",
    )
    app.shot("about-checked")
    print("  ok: update check ->", next(l for l in app.text().splitlines() if any(s in l for s in ("latest version", "is available", "Couldn't check"))))
    app.click_text("✕")
    time.sleep(0.3)


def png(path, w, h, rgb):
    """Write a solid-colour RGB PNG (no image library needed)."""
    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    raw = b"".join(b"\x00" + bytes(rgb) * w for _ in range(h))
    data = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
    data += chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")
    open(path, "wb").write(data)


def invoke(app, cmd, args=None):
    return app.js("return window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1])", cmd, args or {})


def reload_list(app):
    # Closing any dialog reloads the list (Main.closeAll).
    app.click_text("☰")
    app.click_text("Providers")
    app.wait_text("Providers")
    app.click_text("✕")
    time.sleep(0.8)


def row_img(app, label):
    return app.js(
        "const r=[...document.querySelectorAll('[data-account-id]')].find(r=>r.querySelector('.name').innerText.trim()===arguments[0]);"
        "const i=r&&r.querySelector('img');return i?i.getAttribute('src'):null",
        label,
    )


def icons(app):
    print("custom icons")
    red, blue = os.path.join(WORK, "red.png"), os.path.join(WORK, "blue.png")
    png(red, 40, 40, (220, 30, 30))
    png(blue, 60, 20, (30, 30, 220))
    view = invoke(app, "accounts")
    db_path = view["db_path"]
    delta = next(g for g in view["groups"] if g["provider"]["name"] == "Delta")
    d1 = delta["accounts"][0]

    # Per-account icon: this app only.
    invoke(app, "set_account_icon", {"dbPath": db_path, "id": d1["id"], "path": red})
    reload_list(app)
    app.wait(lambda: (row_img(app, d1["name"]) or "").startswith("data:image/png"), "account icon rendered")
    acct_src = row_img(app, d1["name"])
    st = json.load(open(os.path.join(SETTINGS_DIR, "settings.json")))
    check(str(d1["id"]) in st["layout"][db_path]["icons"], "account icon recorded in this app's settings only")

    # Provider image: upstream layout, visible to GNOME Authenticator.
    invoke(app, "set_provider_image", {"id": delta["provider"]["id"], "path": blue})
    uri = sqlite3.connect(db_path).execute("SELECT image_uri FROM providers WHERE id=?", (delta["provider"]["id"],)).fetchone()[0]
    cache = os.path.join(os.environ["XDG_CACHE_HOME"], "authenticator", "favicons")
    check(bool(uri) and "/" not in uri and all(os.path.isfile(os.path.join(cache, f"{uri}_{n}x{n}")) for n in (32, 96)),
          "provider image stored as image_uri + {uri}_32x32/_96x96 in the favicon cache")
    reload_list(app)
    others = [a["name"] for a in delta["accounts"][1:]]
    if others:
        app.wait(lambda: (row_img(app, others[0]) or "").startswith("data:image/png"), "provider image on other accounts")
    check(row_img(app, d1["name"]) == acct_src, "account icon wins over the provider image")

    # Remove the account icon: falls back to the provider image.
    invoke(app, "set_account_icon", {"dbPath": db_path, "id": d1["id"], "path": None})
    reload_list(app)
    app.wait(lambda: (row_img(app, d1["name"]) or "") not in ("", acct_src), "fallback to provider image")
    st = json.load(open(os.path.join(SETTINGS_DIR, "settings.json")))
    check(not st.get("layout", {}).get(db_path, {}).get("icons"), "account icon entry removed")
    check(not any(f.startswith(f"{d1['id']}-") for f in os.listdir(os.path.join(SETTINGS_DIR, "account-icons"))),
          "account icon files removed")

    # Not an image: refused, nothing changes.
    txt = os.path.join(WORK, "notes.txt")
    open(txt, "w").write("hello")
    err = app.js("return window.__TAURI_INTERNALS__.invoke('set_account_icon', arguments[0]).then(()=>null, e=>String(e))",
                 {"dbPath": db_path, "id": d1["id"], "path": txt})
    check(err and "not an image" in err, f"non-image refused ({err})")
    app.shot("icons")

    print("account details icon controls")
    invoke(app, "set_account_icon", {"dbPath": db_path, "id": d1["id"], "path": red})
    reload_list(app)
    app.js("document.querySelector(`[data-account-id=\"${arguments[0]}\"] button[aria-label^=Details]`).click()", d1["id"])
    app.wait_text("This account only")
    t = app.text()
    check("Remove" in t and "Reset" in t and "also shown in GNOME Authenticator" in t, "details offer account and provider image controls")
    app.shot("details-icons")
    app.click_text("Cancel")
    time.sleep(0.5)


def lock(app):
    print("lock hides codes")
    app.click_text("☰")
    app.click_text("Preferences")
    app.wait_text("Privacy")
    check(app.js("return [...document.querySelectorAll('button')].find(b=>b.innerText.includes('Reset order')).disabled") is False, "Reset order enabled once order is customised")
    app.js("const a=document.querySelectorAll('input[autocomplete=new-password]');for(const i of a){i.value='pw123';i.dispatchEvent(new Event('input',{bubbles:true}))}")
    app.click_text("Set password")
    app.wait_text("Change password")
    app.click_text("Close")
    time.sleep(0.5)
    app.js("document.querySelector('button[aria-label^=Lock]').click()")
    app.wait_text("Authenticator is locked")
    check(app.js("return document.querySelectorAll('.code').length") == 0, "no codes rendered while locked")


def main():
    app = App()
    try:
        first_run(app)
        regression(app)
        select_and_copy(app)
        paste_elsewhere(app)
        wobbly_click(app)
        pins_and_keyboard(app)
        dragging(app)
        save_failure(app)
        expected = app.sections()
        app.shot("before-restart")
        about(app)
        icons(app)
        lock(app)
    finally:
        app.close()

    print("restart: layout persists")
    time.sleep(1)
    app = App()
    try:
        app.wait(lambda: len(app.js("return document.querySelectorAll('[data-group]')") or []) > 0, "list after restart")
        time.sleep(0.5)
        got = app.sections()
        check(got == expected, "pins, group order and account order survive a restart")
        app.shot("after-restart")
    finally:
        app.close()
    print("E2E PASS")


if __name__ == "__main__":
    main()
