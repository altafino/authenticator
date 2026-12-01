"""End-to-end tests for the account list, pins and ordering.

Run through tests/e2e/run.sh (sets up an isolated environment). Drives the real
app via WebKitWebDriver; codes are checked against oathtool.

Regression cases (behaviour that must not change): codes match oathtool, click
copies, HOTP advances on copy, multi-term search, empty state, lock hides codes.
Feature cases: pin (button, Ctrl+D), Alt+Up/Down incl. bounds, drag within a
group, group drag with edge auto-scroll, save failure reverts, persistence
across restart.
"""
import base64
import json
import os
import subprocess
import time
import urllib.request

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

    def code_of(self, label):
        return self.js(
            "const r=[...document.querySelectorAll('[data-account-id]')].find(r=>r.querySelector('.name').innerText.trim()===arguments[0]);"
            "const c=r&&r.querySelector('.code');return c?c.innerText.replace(/\\s/g,''):null",
            label,
        )

    def drag(self, handle_js, target_y_js, hold=0.0):
        """Synthesize a pointer drag from a handle to a viewport y."""
        self.js(
            f"""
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
        self.js(f"window.dispatchEvent(new PointerEvent('pointerup', {{clientX: window.__dragX, clientY: {target_y_js}, pointerId: 7}}))")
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
    app.wait_text("Git repo")
    t = app.text()
    check("v0.1.0" in t and "altafino" in t and "github.com/altafino/authenticator" in t, "About shows release, author and repo")
    app.shot("about")
    app.click_text("✕")
    time.sleep(0.3)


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
        pins_and_keyboard(app)
        dragging(app)
        save_failure(app)
        expected = app.sections()
        app.shot("before-restart")
        about(app)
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
