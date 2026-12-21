<script>
  import { app, act, toast } from "../lib/store.svelte.js";
  import { api, pickFolder, bytes, personName } from "../lib/api.js";

  let people = $state([]);
  let albums = $state([]);
  let chosen = $state(new Set()); // "category:key" | "person:id" | "album:id"
  let target = $state(localStorage.getItem("exportTarget") ?? "");
  let mode = $state("copy");
  let byYear = $state(false);
  let preview = $state(null);
  let allPeople = $state(false);
  let shownPeople = $derived(allPeople ? people : people.filter((p) => p.name));
  let busy = $derived(app.job && !app.job.finished);

  $effect(() => {
    app.version;
    api.people(false).then((r) => (people = r));
    api.albums().then((r) => (albums = r));
  });

  let groups = $derived(
    [...chosen].map((s) => {
      const [kind, v] = s.split(":");
      return { kind, value: kind === "category" ? v : +v };
    }),
  );

  function toggle(k) {
    const s = new Set(chosen);
    s.has(k) ? s.delete(k) : s.add(k);
    chosen = s;
    preview = null;
  }

  async function choose() {
    const p = await pickFolder("เลือกโฟลเดอร์ปลายทาง");
    if (p) {
      target = p;
      localStorage.setItem("exportTarget", p);
      preview = null;
    }
  }

  let req = $derived({ groups, target, mode, by_year: byYear });

  async function doPreview() {
    try {
      preview = await api.exportPreview(req);
    } catch (e) {
      toast(String(e), true);
    }
  }

  async function run() {
    await act(() => api.exportRun(req));
    preview = null;
  }
</script>

<div class="page">
  <h1>ส่งออกไปโฟลเดอร์</h1>
  <p class="muted">
    คัดลอกรูปตามหมวด / บุคคล / อัลบั้ม ไปเป็นโฟลเดอร์จริงในที่ที่เลือก เช่น <code>ปลายทาง/ทะเล/</code>, <code>ปลายทาง/แม่/</code>
    — <b>ไฟล์ต้นฉบับไม่ถูกย้ายหรือลบ</b> และไม่เขียนทับไฟล์ที่มีอยู่แล้ว (ส่งออกซ้ำได้ จะข้ามไฟล์ที่เคยส่งแล้ว)
  </p>

  <div class="cols">
    <section class="card stack">
      <h2>1. เลือกสิ่งที่จะส่งออก</h2>
      <b class="small muted">หมวดหมู่</b>
      <div class="chips">
        {#each app.categories.filter((c) => c.count && !c.hidden) as c}
          <label class={["chip", (chosen.has(`category:${c.key}`)) && "on"]}>
            <input type="checkbox" checked={chosen.has(`category:${c.key}`)} onchange={() => toggle(`category:${c.key}`)} />
            {c.name} <span class="muted">{c.count}</span></label>
        {/each}
      </div>
      {#if people.length}
        <div class="row"><b class="small muted grow">บุคคล</b>
          <label class="small muted"><input type="checkbox" bind:checked={allPeople} /> รวมคนที่ยังไม่ตั้งชื่อ ({people.length - people.filter((p) => p.name).length})</label></div>
        {#if !shownPeople.length}<p class="small muted">ยังไม่มีบุคคลที่ตั้งชื่อ — ตั้งชื่อที่หน้า "บุคคล" ก่อน แล้วโฟลเดอร์จะใช้ชื่อนั้น</p>{/if}
        <div class="chips">
          {#each shownPeople as p}
            <label class={["chip", (chosen.has(`person:${p.id}`)) && "on"]}>
              <input type="checkbox" checked={chosen.has(`person:${p.id}`)} onchange={() => toggle(`person:${p.id}`)} />
              {personName(p)} <span class="muted">{p.photos}</span></label>
          {/each}
        </div>
      {/if}
      {#if albums.length}
        <b class="small muted">อัลบั้ม</b>
        <div class="chips">
          {#each albums as a}
            <label class={["chip", (chosen.has(`album:${a.id}`)) && "on"]}>
              <input type="checkbox" checked={chosen.has(`album:${a.id}`)} onchange={() => toggle(`album:${a.id}`)} />
              {a.name} <span class="muted">{a.count}</span></label>
          {/each}
        </div>
      {/if}
    </section>

    <section class="card stack">
      <h2>2. ปลายทาง</h2>
      <div class="row">
        <input class="grow" value={target} placeholder="ยังไม่ได้เลือก" readonly />
        <button onclick={choose}>เลือก…</button>
      </div>
      <label class="row"><input type="radio" bind:group={mode} value="copy" onchange={() => (preview = null)} /> คัดลอกไฟล์ (ปลอดภัยสุด ใช้พื้นที่เพิ่ม)</label>
      <label class="row"><input type="radio" bind:group={mode} value="hardlink" onchange={() => (preview = null)} /> ฮาร์ดลิงก์ (ไม่เปลืองพื้นที่ ต้องอยู่ไดรฟ์เดียวกัน — ถ้าไม่ได้จะคัดลอกแทน)</label>
      <label class="row"><input type="checkbox" bind:checked={byYear} onchange={() => (preview = null)} /> แยกโฟลเดอร์ย่อยตามปี</label>

      <div class="row">
        <button disabled={!groups.length || !target} onclick={doPreview}>ดูตัวอย่าง</button>
        <button class="primary" disabled={!preview || busy || preview.files === preview.already} onclick={run}>เริ่มส่งออก</button>
      </div>

      {#if preview}
        <div class="stack small">
          <div>จะสร้าง {preview.folders.length} โฟลเดอร์ · {preview.files.toLocaleString()} ไฟล์
            {#if preview.already}(มีอยู่แล้ว {preview.already} จะข้าม){/if}
            · ใช้พื้นที่ประมาณ {mode === "copy" ? bytes(preview.new_bytes) : "~0 (ถ้าอยู่ไดรฟ์เดียวกัน)"}</div>
          <ul>{#each preview.folders as [n, c]}<li>{n} — {c} รูป</li>{/each}</ul>
          {#if preview.sample.length}
            <div class="muted">ตัวอย่าง:</div>
            {#each preview.sample as [s, d]}<div class="mono">{s}<br />→ {d}</div>{/each}
          {/if}
        </div>
      {/if}
    </section>
  </div>
</div>

<style>
  .cols { display: grid; grid-template-columns: 1fr 1fr; gap: 16px; align-items: start; }
  @media (max-width: 1050px) { .cols { grid-template-columns: 1fr; } }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .chip { display: inline-flex; gap: 6px; align-items: center; padding: 4px 10px; border: 1px solid var(--line); border-radius: 99px; cursor: pointer; }
  .chip.on { border-color: var(--accent); background: var(--accent-soft); }
  .chip input { display: none; }
  .mono { font-family: ui-monospace, monospace; word-break: break-all; padding: 4px 0; border-bottom: 1px dashed var(--line); }
  ul { margin: 0; padding-left: 18px; }
  code { background: var(--accent-soft); padding: 0 4px; border-radius: 4px; }
</style>
