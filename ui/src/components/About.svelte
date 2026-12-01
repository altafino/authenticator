<script lang="ts">
  import { getVersion } from "@tauri-apps/api/app";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import Modal from "./Modal.svelte";

  let { onclose }: { onclose: () => void } = $props();

  const REPO = "https://github.com/altafino/authenticator";
  const AUTHOR = "altafino";
  const commit = __GIT_COMMIT__;

  let version = $state("");
  getVersion().then((v) => (version = v)).catch(() => (version = "unknown"));

  const releaseUrl = $derived(version && version !== "unknown" ? `${REPO}/releases/tag/v${version}` : `${REPO}/releases`);
</script>

<Modal title="About" {onclose}>
  <div class="stack about">
    <div class="head">
      <h3>Authenticator</h3>
      <p class="muted">Two-factor codes, data-compatible with GNOME Authenticator</p>
    </div>
    <dl>
      <dt>Release</dt>
      <dd>
        <button class="link" onclick={() => openUrl(releaseUrl)}>{version ? `v${version}` : "…"}</button>
        {#if commit !== "unknown"}<span class="muted">({commit})</span>{/if}
      </dd>
      <dt>Author</dt>
      <dd>{AUTHOR}</dd>
      <dt>Git repo</dt>
      <dd><button class="link" onclick={() => openUrl(REPO)}>{REPO.replace("https://", "")}</button></dd>
      <dt>License</dt>
      <dd>GPL-3.0-or-later</dd>
    </dl>
    <p class="muted small">
      Based on <button class="link" onclick={() => openUrl("https://gitlab.gnome.org/World/Authenticator")}>GNOME Authenticator</button>
      by Bilal Elmoussaoui.
    </p>
  </div>
</Modal>

<style>
  .head h3 {
    margin: 0;
  }
  .head p {
    margin: 2px 0 0;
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
  .link {
    border: none;
    background: none;
    padding: 0;
    color: var(--accent);
    cursor: pointer;
    text-decoration: underline;
    font: inherit;
  }
  .small {
    font-size: 0.85em;
  }
</style>
