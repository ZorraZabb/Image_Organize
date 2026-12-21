<script>
  import { app, act } from "../lib/store.svelte.js";
  import { api, src } from "../lib/api.js";
  import PhotoGrid from "../components/PhotoGrid.svelte";
  import Icon from "../components/Icon.svelte";

  let ov = $derived(app.info.overview);
  let running = $derived(app.job && !app.job.finished);
  // one-time "what next" card once the first photos are in
  let tipDone = $state(localStorage.getItem("tipDone") === "1");
  function closeTip() {
    tipDone = true;
    localStorage.setItem("tipDone", "1");
  }

  let current = $state(null); // category key
  let showHidden = $state(false);
  let cats = $derived(app.categories.filter((c) => (showHidden || !c.hidden) && (c.count > 0 || showHidden)));
  let cat = $derived(app.categories.find((c) => c.key === current));
  let thumbFor = (c) => src(c.cover);

  function rename(c) {
    const n = prompt(`ตั้งชื่อหมวด (เว้นว่าง = ใช้ชื่อเดิม "${c.default_name}")`, c.name);
    if (n !== null) act(() => api.renameCategory(c.key, n), "เปลี่ยนชื่อแล้ว");
  }
</script>

<div class="page">
  {#if cat}
    <div class="header">
      <button onclick={() => (current = null)}><Icon name="chevron-left" size={14} /> หมวดหมู่</button>
      <h1 class="grow">{cat.name}</h1>
      <button onclick={() => rename(cat)}>เปลี่ยนชื่อ</button>
      <button onclick={() => act(() => api.hideCategory(cat.key, !cat.hidden), cat.hidden ? "แสดงหมวดนี้แล้ว" : "ซ่อนหมวดนี้แล้ว")}>{cat.hidden ? "เลิกซ่อน" : "ซ่อนหมวดนี้"}</button>
    </div>
    <PhotoGrid filter={{ kind: "category", value: cat.key }} empty="ไม่มีรูปในหมวดนี้" />
  {:else}
    <div class="header">
      <h1 class="grow">หมวดหมู่</h1>
      <label class="small muted"><input type="checkbox" bind:checked={showHidden} /> แสดงหมวดที่ซ่อน/ว่าง</label>
    </div>
    <p class="muted">โปรแกรมจัดหมวดให้อัตโนมัติ ถ้ารูปไหนผิดหมวด เปิดรูปแล้วเลือกหมวดใหม่ได้ หรือเลือกหลายรูปแล้วย้ายพร้อมกัน</p>

    {#if ov.photos && !tipDone && !running}
      <div class="card tip">
        <Icon name="sparkles" size={22} class="accent" />
        <div class="grow stack">
          <b>จัดรูปเสร็จแล้ว ลองทำต่อได้เลย</b>
          <ul>
            <li>ตั้งชื่อให้แต่ละคนในหน้า <button class="link" onclick={() => (app.view = "people")}>บุคคล</button></li>
            <li>ค้นรูปด้วยคำที่ช่องค้นหาด้านซ้าย เช่น "ทะเล" หรือ "ใบเสร็จ"</li>
            <li>อยากได้เป็นโฟลเดอร์จริง ใช้เมนู <button class="link" onclick={() => (app.view = "export")}>ส่งออกไปโฟลเดอร์</button></li>
          </ul>
        </div>
        <button class="close" onclick={closeTip} aria-label="ปิดคำแนะนำ"><Icon name="x" size={16} /></button>
      </div>
    {/if}

    {#if !cats.length}
      <div class="empty stack">
        {#if running}
          <b>กำลังวิเคราะห์รูป…</b>
          <span>หมวดหมู่จะทยอยขึ้นที่นี่ระหว่างที่โปรแกรมทำงาน ดูความคืบหน้าได้ที่มุมซ้ายล่าง</span>
        {:else if ov.pending}
          <b>มีรูปรอวิเคราะห์ {ov.pending.toLocaleString()} รูป</b>
          <div><button class="primary" onclick={() => act(api.startIndexing)}><Icon name="play" size={14} /> จัดรูปตอนนี้</button></div>
        {:else}
          <b>ยังไม่มีรูป</b>
          <span>เพิ่มโฟลเดอร์ที่เก็บรูป แล้วโปรแกรมจะจัดหมวดให้อัตโนมัติ</span>
          <div><button class="primary" onclick={() => (app.view = "folders")}><Icon name="folder" size={14} /> ไปที่โฟลเดอร์รูป</button></div>
        {/if}
      </div>
    {/if}
    <div class="tiles">
      {#each cats as c (c.key)}
        <button class={["tile", (c.hidden) && "dim"]} onclick={() => (current = c.key)}>
          <div class="img" style="background-image:url('{thumbFor(c)}')"></div>
          <div class="meta"><b>{c.name}</b><span class="muted small">{c.count.toLocaleString()}</span></div>
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .dim { opacity: .5; }
  .tip { display: flex; gap: 14px; align-items: flex-start; border-color: var(--accent); }
  .tip :global(.accent) { color: var(--accent); }
  .tip ul { margin: 0; padding-left: 18px; display: flex; flex-direction: column; gap: 4px; }
  .close { border: none; background: none; padding: 4px; color: var(--muted); }
  .empty.stack { align-items: center; }
</style>
