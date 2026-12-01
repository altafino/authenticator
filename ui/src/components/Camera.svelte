<script lang="ts">
  // Camera QR scanning in the webview: frames are converted to grayscale and
  // decoded in Rust (rqrr). Falls back gracefully when no camera is available.
  import { onDestroy, onMount } from "svelte";
  import { api, errorText, type Scanned } from "../lib/api";

  let { onresult, oncancel }: { onresult: (s: Scanned) => void; oncancel: () => void } = $props();

  let video = $state<HTMLVideoElement>();
  let error = $state<string | null>(null);
  let stream: MediaStream | null = null;
  let timer: ReturnType<typeof setInterval> | undefined;
  let scanning = false;

  onMount(async () => {
    if (!navigator.mediaDevices?.getUserMedia) {
      error = "No camera access is available in this environment. Use a QR image, a screenshot or paste an image instead.";
      return;
    }
    try {
      stream = await navigator.mediaDevices.getUserMedia({ video: { facingMode: "environment" }, audio: false });
      video!.srcObject = stream;
      await video!.play();
      timer = setInterval(scan, 350);
    } catch (e) {
      error = `No camera found or access was denied (${errorText(e)}).`;
    }
  });

  onDestroy(() => {
    clearInterval(timer);
    stream?.getTracks().forEach((t) => t.stop());
  });

  const canvas = document.createElement("canvas");

  async function scan() {
    if (scanning || !video || video.videoWidth === 0) return;
    scanning = true;
    try {
      const scale = Math.min(1, 640 / video.videoWidth);
      const w = Math.round(video.videoWidth * scale);
      const h = Math.round(video.videoHeight * scale);
      canvas.width = w;
      canvas.height = h;
      const ctx = canvas.getContext("2d", { willReadFrequently: true })!;
      ctx.drawImage(video, 0, 0, w, h);
      const { data } = ctx.getImageData(0, 0, w, h);
      const luma = new Uint8Array(w * h);
      for (let i = 0, j = 0; j < luma.length; i += 4, j++) {
        luma[j] = (data[i] * 299 + data[i + 1] * 587 + data[i + 2] * 114) / 1000;
      }
      let bin = "";
      for (let i = 0; i < luma.length; i += 0x8000) bin += String.fromCharCode(...luma.subarray(i, i + 0x8000));
      const result = await api.scanFrame(w, h, btoa(bin));
      if (result) {
        clearInterval(timer);
        onresult(result);
      }
    } catch (e) {
      error = errorText(e);
    } finally {
      scanning = false;
    }
  }
</script>

<div class="stack">
  {#if error}
    <p class="warn" role="alert">{error}</p>
  {:else}
    <!-- svelte-ignore a11y_media_has_caption -->
    <video bind:this={video} playsinline muted></video>
    <p class="small muted">Point the camera at a QR code.</p>
  {/if}
  <button onclick={oncancel}>Back</button>
</div>

<style>
  video {
    width: 100%;
    border-radius: 12px;
    background: #000;
    aspect-ratio: 4 / 3;
    object-fit: cover;
  }
  p {
    margin: 0;
  }
</style>
