<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { writeText } from "@tauri-apps/plugin-clipboard-manager";
  import { api, errorText, type AboutInfo, type InstallKind, type UpdateCheck } from "../lib/api";
  import { toast } from "../lib/stores.svelte";
  import Modal from "./Modal.svelte";
  import icon from "../../../assets/icon.svg";

  let { onclose }: { onclose: () => void } = $props();

  const REPO = "https://github.com/altafino/authenticator";
  const UPSTREAM = "https://gitlab.gnome.org/World/Authenticator";
  const commit = __GIT_COMMIT__;
  const commitDate = __GIT_DATE__;

  const KIND_LABEL: Record<InstallKind, string> = {
    appimage: "AppImage",
    flatpak: "Flatpak",
    arch: "Arch package (built from source)",
    deb: "Debian package (.deb)",
    rpm: "RPM package (.rpm)",
    dmg: "macOS app (.dmg)",
    msi: "Windows installer (.msi)",
    dev: "Development build",
    other: "Manual install",
  };
  const OS_LABEL: Record<string, string> = { linux: "Linux", macos: "macOS", windows: "Windows" };

  let info = $state<AboutInfo | null>(null);
  let dbPath = $state<string | null>(null);
  let store = $state<string | null>(null);
  let check = $state<
    | { state: "idle" }
    | { state: "checking" }
    | { state: "done"; result: UpdateCheck }
    | { state: "error"; message: string }
  >({ state: "idle" });

  api.aboutInfo().then((i) => (info = i)).catch(() => {});
  api
    .appInfo()
    .then((a) => ((dbPath = a.db_path), (store = a.store_backend)))
    .catch(() => {});

  const version = $derived(info?.version ?? "");
  const releaseUrl = $derived(version ? `${REPO}/releases/tag/v${version}` : `${REPO}/releases`);
  const kindLabel = $derived(info ? KIND_LABEL[info.install_kind] : "…");
  const system = $derived(info ? `${OS_LABEL[info.os] ?? info.os} · ${info.arch}` : "…");

  async function checkNow() {
    check = { state: "checking" };
    try {
      check = { state: "done", result: await api.checkUpdate() };
    } catch (e) {
      check = { state: "error", message: errorText(e) };
    }
  }

  function day(iso: string | null): string {
    if (!iso) return "";
    const d = new Date(iso);
    return isNaN(d.getTime()) ? "" : d.toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
  }

  /** What to tell the user about getting the new version, until in-app installing lands. */
  function howToUpdate(kind: InstallKind | undefined): string {
    switch (kind) {
      case "arch":
        return "Rebuild the package to update: make install, or makepkg -si in packaging/arch.";
      case "dev":
        return "This is a development build: pull and rebuild to update.";
      default:
        return "Download the installer for your system from the release page.";
    }
  }

  async function copyDetails() {
    const lines = [
      `Authenticator ${version ? `v${version}` : "(unknown version)"}${commit !== "unknown" ? ` (${commit}, ${commitDate})` : ""}`,
      `Installed as: ${kindLabel}`,
      `System: ${system}`,
    ];
    if (store) lines.push(`Secret store: ${store}`);
    try {
      await writeText(lines.join("\n"));
      toast("Details copied");
    } catch (e) {
      toast(`Couldn't copy: ${errorText(e)}`, "error");
    }
  }
</script>

<Modal title="About" {onclose}>
  <div class="stack about">
    <div class="hero">
      <img src={icon} alt="" width="72" height="72" />
      <div>
        <h3>Authenticator</h3>
        <p class="muted">Two-factor codes, data-compatible with GNOME Authenticator</p>
        <p class="version">
          <button class="link" onclick={() => openUrl(releaseUrl)} title="Open the release page">
            {version ? `Version ${version}` : "Version …"}
          </button>
          {#if commit !== "unknown"}<span class="muted">· {commit} · {commitDate}</span>{/if}
        </p>
      </div>
    </div>

    <section class="update" aria-live="polite">
      {#if check.state === "idle"}
        <span class="grow muted">Check whether a newer release is out.</span>
        <button onclick={checkNow}>Check for updates</button>
      {:else if check.state === "checking"}
        <span class="grow muted">Checking GitHub…</span>
        <button disabled>Check for updates</button>
      {:else if check.state === "error"}
        <span class="grow error">Couldn't check for updates. {check.message}</span>
        <button onclick={checkNow}>Try again</button>
      {:else if check.result.newer}
        {@const r = check.result}
        <div class="grow">
          <strong>Version {r.latest} is available</strong>
          {#if r.published_at}<span class="muted">· released {day(r.published_at)}</span>{/if}
          <p class="muted small hint">{howToUpdate(info?.install_kind)}</p>
        </div>
        <button class="primary" onclick={() => openUrl(r.url)}>What's new</button>
      {:else}
        <span class="grow ok">
          ✓ You're on the latest version{check.result.latest !== check.result.current
            ? ` (newest release is ${check.result.latest})`
            : ""}.
        </span>
        <button onclick={checkNow}>Check again</button>
      {/if}
    </section>

    <dl>
      <dt>Installed as</dt>
      <dd>{kindLabel}</dd>
      <dt>System</dt>
      <dd>{system}</dd>
      {#if dbPath}
        <dt>Database</dt>
        <dd class="path">{dbPath}</dd>
      {/if}
      {#if store}
        <dt>Secret store</dt>
        <dd>{store}</dd>
      {/if}
      <dt>Author</dt>
      <dd>altafino</dd>
      <dt>License</dt>
      <dd>GPL-3.0-or-later</dd>
    </dl>

    <div class="links">
      <button class="link" onclick={() => openUrl(releaseUrl)}>Release notes</button>
      <button class="link" onclick={() => openUrl(REPO)}>Source code</button>
      <button class="link" onclick={() => openUrl(`${REPO}/issues/new`)}>Report a problem</button>
      <span class="grow"></span>
      <button class="small-btn" onclick={copyDetails} title="Version, install type and system, for bug reports">
        Copy details
      </button>
    </div>

    <p class="muted small credit">
      Based on <button class="link" onclick={() => openUrl(UPSTREAM)}>GNOME Authenticator</button> by Bilal
      Elmoussaoui.
    </p>
  </div>
</Modal>

<style>
  .hero {
    display: flex;
    gap: 16px;
    align-items: center;
  }
  .hero img {
    flex: none;
  }
  .hero h3 {
    margin: 0;
    font-size: 1.25em;
  }
  .hero p {
    margin: 2px 0 0;
  }
  .version {
    font-size: 0.9em;
  }
  .update {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .update strong {
    font-weight: 600;
  }
  .hint {
    margin: 4px 0 0;
  }
  .ok {
    color: var(--text);
  }
  .error {
    color: var(--danger);
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 16px;
    margin: 0;
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .path {
    font-size: 0.9em;
  }
  .links {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 16px;
    padding-top: 10px;
    border-top: 1px solid var(--border);
  }
  .link {
    border: none;
    background: none;
    padding: 0;
    color: var(--accent);
    cursor: pointer;
    text-decoration: underline;
    font: inherit;
  }
  .small-btn {
    font-size: 0.9em;
    padding: 4px 10px;
  }
  .small {
    font-size: 0.85em;
  }
  .credit {
    margin: 0;
  }
</style>
