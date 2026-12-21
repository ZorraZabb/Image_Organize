<script>
  import { app, act } from "../lib/store.svelte.js";
  import { api, pickFolder } from "../lib/api.js";
  import Icon from "../components/Icon.svelte";

  let ov = $derived(app.info.overview);
  let busy = $derived(!!app.info.job || (app.job && !app.job.finished));

  async function addFolder() {
    const p = await pickFolder("เลือกโฟลเดอร์รูป");
    if (p) await act(() => api.addSource(p), "เพิ่มโฟลเดอร์แล้ว — กด \"จัดรูป\" เพื่อวิเคราะห์รูปใหม่");
  }
</script>

<div class="page">
  <div class="header">
    <h1 class="grow">โฟลเดอร์รูป</h1>
    {#if busy}
      <button onclick={api.cancelJob}>หยุด</button>
    {:else}
      <button class="primary" disabled={!ov.sources.length} onclick={() => act(api.startIndexing)}>
        <Icon name="play" size={14} /> {ov.pending ? `จัดรูป (${ov.pending.toLocaleString()} รูปใหม่)` : "ตรวจหารูปใหม่"}
      </button>
    {/if}
  </div>
  <p class="muted">โปรแกรมอ่านรูปจากโฟลเดอร์เหล่านี้ — ไม่ย้าย ไม่แก้ไข และไม่ลบไฟล์ต้นฉบับ</p>

  <section class="card stack">
    {#each ov.sources as s (s.id)}
      <div class="row source">
        <Icon name="folder" />
        <span class="grow path" title={s.path}>{s.path}</span>
        <span class="muted">{s.photos.toLocaleString()} รูป</span>
        <button class="link" onclick={() => api.reveal(s.path)}>เปิด</button>
        <button class="link danger" disabled={busy}
          onclick={() => confirm(`เอาโฟลเดอร์นี้ออกจากโปรแกรม?\n(ไฟล์รูปจริงไม่ถูกลบ)\n\n${s.path}`) && act(() => api.removeSource(s.id))}>เอาออก</button>
      </div>
    {:else}
      <div class="empty">ยังไม่มีโฟลเดอร์ — เพิ่มโฟลเดอร์ที่เก็บรูป เช่น รูปจากมือถือหรือกล้อง</div>
    {/each}
    <div><button onclick={addFolder}><Icon name="plus" size={14} /> เพิ่มโฟลเดอร์</button></div>
  </section>

  {#if ov.photos}
    <section class="stats">
      <div class="stat"><b>{ov.photos.toLocaleString()}</b><span class="muted small">รูป</span></div>
      <div class="stat"><b>{ov.people.toLocaleString()}</b><span class="muted small">บุคคล</span></div>
      {#if ov.duplicates}
        <button class="stat" onclick={() => (app.view = "duplicates")}><b>{ov.duplicates.toLocaleString()}</b><span class="muted small">รูปซ้ำ</span></button>
      {/if}
      {#if ov.errors}
        <button class="stat warn" onclick={() => (app.view = "errors")}><b>{ov.errors}</b><span class="small">รูปเปิดไม่ได้</span></button>
      {/if}
      {#if ov.missing}
        <div class="stat"><b>{ov.missing}</b><span class="muted small">รูปหายไปจากดิสก์</span></div>
      {/if}
    </section>
  {/if}
</div>

<style>
  .source { padding: 8px 0; border-bottom: 1px solid var(--line); }
  .path { font-family: ui-monospace, monospace; font-size: 13px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .stats { display: grid; grid-template-columns: repeat(auto-fill, minmax(140px, 1fr)); gap: 12px; }
  .stat { display: flex; flex-direction: column; gap: 2px; padding: 14px 16px; background: var(--panel); border: 1px solid var(--line); border-radius: var(--radius); text-align: left; }
  .stat b { font-size: 22px; font-weight: 600; }
  .stat.warn { color: var(--danger); }
</style>
