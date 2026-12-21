<script>
  import { app } from "../lib/store.svelte.js";
  import { bytes } from "../lib/api.js";
  import Icon from "./Icon.svelte";

  /** onpick(preset) is called when the user chooses a different preset */
  let { onpick, disabled = false } = $props();

  let info = $derived(app.info);
  let s = $derived(info.settings);
  const model = (id) => info.models.find((m) => m.id === id);
  let active = $derived(info.presets.find((p) => p.clip === s.clip_model && p.face === s.face_model)?.id ?? "custom");
  let presets = $derived(
    info.presets.map((p) => ({
      p,
      ok: !!model(p.clip)?.available,
      dl: (model(p.clip)?.download_bytes ?? 0) + (model(p.face)?.download_bytes ?? 0),
    })),
  );
</script>

<div class="presets" role="radiogroup" aria-label="ความแม่นยำ">
  {#each presets as { p, ok, dl } (p.id)}
    <button class={["preset", active === p.id && "sel"]} role="radio" aria-checked={active === p.id}
      disabled={!ok || disabled} onclick={() => active !== p.id && onpick(p)}>
      <span class="row"><b class="grow">{p.th}</b>{#if active === p.id}<Icon name="check" size={16} />{/if}</span>
      <span class="muted small">{p.note}</span>
      <span class="small dl">{!ok ? "ยังไม่รองรับในเวอร์ชันนี้" : dl ? `ดาวน์โหลด ${bytes(dl)} ครั้งแรก` : "ติดตั้งแล้ว"}</span>
    </button>
  {/each}
</div>

<style>
  .presets { display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 10px; }
  .preset { display: flex; flex-direction: column; gap: 4px; text-align: left; padding: 12px 14px; min-height: 96px; }
  .preset.sel { border-color: var(--accent); background: var(--accent-soft); color: var(--text); }
  .preset.sel .row { color: var(--accent); }
  .dl { margin-top: auto; }
</style>
