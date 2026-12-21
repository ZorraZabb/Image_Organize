<script>
  import { app, act, refresh } from "../lib/store.svelte.js";
  import { api, pickFolder, bytes } from "../lib/api.js";

  let info = $derived(app.info);
  let s = $derived(info.settings);
  let ov = $derived(info.overview);
  let busy = $derived(!!info.job || (app.job && !app.job.finished));

  const model = (id) => info.models.find((m) => m.id === id);
  let activePreset = $derived(info.presets.find((p) => p.clip === s.clip_model && p.face === s.face_model)?.id ?? "custom");

  async function addFolder() {
    const p = await pickFolder("เลือกโฟลเดอร์รูป");
    if (p) await act(() => api.addSource(p), "เพิ่มโฟลเดอร์แล้ว — กด 'เริ่มจัดรูป' เพื่อวิเคราะห์");
  }

  async function save(patch, msg) {
    await act(() => api.saveSettings({ ...s, ...patch }), msg);
  }

  function presetDownload(p) {
    return (model(p.clip)?.download_bytes ?? 0) + (model(p.face)?.download_bytes ?? 0);
  }

  // face strictness slider: shown as 1..5 (strict -> loose)
  const levels = [0.4, 0.45, 0.5, 0.55, 0.6];
  let level = $derived(levels.reduce((b, v, i) => (Math.abs(v - s.face_distance) < Math.abs(levels[b] - s.face_distance) ? i : b), 0));
</script>

<div class="page">
  <div class="header">
    <h1 class="grow">คลังรูป</h1>
    {#if busy}
      <button onclick={api.cancelJob}>หยุด</button>
    {:else}
      <button class="primary" disabled={!ov.sources.length} onclick={() => act(api.startIndexing)}>
        ▶ เริ่มจัดรูป{ov.pending ? ` (${ov.pending.toLocaleString()} รูปรอวิเคราะห์)` : ""}
      </button>
    {/if}
  </div>

  <section class="card stack">
    <div class="row"><h2 class="grow">โฟลเดอร์รูป</h2><button onclick={addFolder}>+ เพิ่มโฟลเดอร์</button></div>
    {#if !ov.sources.length}
      <p class="muted">ยังไม่มีโฟลเดอร์ — เพิ่มโฟลเดอร์ที่เก็บรูป (เช่น รูปจากมือถือ) โปรแกรมจะไม่ย้าย/แก้ไข/ลบไฟล์ต้นฉบับ</p>
    {/if}
    {#each ov.sources as src}
      <div class="row source">
        <span class="grow path">{src.path}</span>
        <span class="muted">{src.photos.toLocaleString()} รูป</span>
        <button class="link" onclick={() => api.reveal(src.path)}>เปิด</button>
        <button class="link danger" onclick={() => confirm(`เอาโฟลเดอร์นี้ออกจากคลัง?\n(ไฟล์รูปจริงไม่ถูกลบ)\n\n${src.path}`) && act(() => api.removeSource(src.id))}>เอาออก</button>
      </div>
    {/each}
    <div class="row wrap stats">
      <span><b>{ov.photos.toLocaleString()}</b> รูป</span>
      <span><b>{ov.people.toLocaleString()}</b> บุคคล</span>
      {#if ov.duplicates}<span><b>{ov.duplicates.toLocaleString()}</b> รูปซ้ำ</span>{/if}
      {#if ov.errors}<button class="link" onclick={() => (app.view = "errors")}>{ov.errors} รูปเปิดไม่ได้</button>{/if}
      {#if ov.missing}<span class="muted">{ov.missing} รูปหายไปจากดิสก์</span>{/if}
    </div>
  </section>

  <section class="card stack">
    <h2>ความแม่นยำ / ความเร็ว</h2>
    <div class="presets">
      {#each info.presets.map((p) => ({ p, dl: presetDownload(p), ok: model(p.clip)?.available })) as { p, dl, ok }}
        <button class={["preset", (activePreset === p.id) && "sel"]} disabled={!ok || busy}
          onclick={() => save({ clip_model: p.clip, face_model: p.face }, `ใช้โหมด "${p.th}" — กดเริ่มจัดรูปเพื่อวิเคราะห์ใหม่`)}>
          <b>{p.th}</b>
          <span class="muted small">{p.note}</span>
          <span class="small">{!ok ? "ยังไม่รองรับในเวอร์ชันนี้" : dl ? `ต้องดาวน์โหลด ${bytes(dl)}` : "✓ ติดตั้งแล้ว"}</span>
        </button>
      {/each}
    </div>
    <p class="muted small">เปลี่ยนโหมดแล้วรูปเดิมจะถูกวิเคราะห์ใหม่ด้วยโมเดลใหม่ (ชื่อบุคคล/อัลบั้มที่ตั้งไว้ยังอยู่ครบ)</p>

    <div class="row wrap">
      <span class="grow">ประมวลผลด้วย</span>
      <select value={s.device} disabled={busy} onchange={(e) => save({ device: e.target.value })}>
        <option value="cpu">CPU (ใช้ได้ทุกเครื่อง)</option>
        <option value="gpu" disabled={!info.gpu_backends.length}>
          GPU {info.gpu_backends.length ? `(${info.gpu_backends.join(", ")})` : "— เวอร์ชันนี้ไม่ได้ build มาพร้อม GPU"}
        </option>
      </select>
    </div>
  </section>

  <section class="card stack">
    <h2>การจับกลุ่มหน้าคน</h2>
    <div class="row">
      <span class="small muted">เข้มงวด<br />(แยกคนละเอียด)</span>
      <input class="grow" type="range" min="0" max="4" step="1" value={level} disabled={busy}
        onchange={(e) => save({ face_distance: levels[+e.target.value] })} />
      <span class="small muted" style="text-align:right">หลวม<br />(รวมกลุ่มง่าย)</span>
    </div>
    <p class="muted small">
      ถ้าคนเดียวกันถูกแยกเป็นหลายกลุ่ม → เลื่อนไปทาง "หลวม" · ถ้าคนละคนถูกรวมกัน → เลื่อนไปทาง "เข้มงวด" แล้วกด "จัดกลุ่มใหม่"
      (ชื่อที่ตั้งไว้และหน้าที่แก้ด้วยมือจะไม่หาย)
    </p>
    <div class="row">
      <span class="grow small">รวมเป็นบุคคลเมื่อพบอย่างน้อย
        <select value={s.face_min_photos} disabled={busy} onchange={(e) => save({ face_min_photos: +e.target.value })}>
          {#each [2, 3, 4, 5] as n}<option value={n}>{n}</option>{/each}
        </select> รูป</span>
      <button disabled={busy} onclick={() => act(api.regroupPeople)}>จัดกลุ่มใหม่</button>
    </div>
  </section>

  <p class="muted small">
    🔒 ทุกอย่างทำงานในเครื่องนี้ — รูปไม่ถูกส่งออกไปไหน (อินเทอร์เน็ตใช้แค่ตอนดาวน์โหลดโมเดลครั้งแรกจาก Hugging Face)
    · ข้อมูลโปรแกรมอยู่ที่ <button class="link" onclick={() => api.openPath(info.data_dir)}>{info.data_dir}</button>
    <br />โมเดลหน้าคน InsightFace (buffalo / antelope) อนุญาตให้ใช้ส่วนตัว/ไม่เชิงพาณิชย์เท่านั้น
  </p>
</div>

<style>
  .source { padding: 6px 0; border-bottom: 1px solid var(--line); }
  .path { font-family: ui-monospace, monospace; font-size: 13px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .stats { gap: 18px; }
  .presets { display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 10px; }
  .preset { display: flex; flex-direction: column; gap: 4px; text-align: left; padding: 12px; }
  .preset.sel { border-color: var(--accent); background: var(--accent-soft); }
</style>
