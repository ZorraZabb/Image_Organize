<script>
  import { app, act } from "../lib/store.svelte.js";
  import { api, src } from "../lib/api.js";
  import PhotoGrid from "../components/PhotoGrid.svelte";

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
      <button onclick={() => (current = null)}>‹ หมวดหมู่</button>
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
    <p class="muted">โปรแกรมจัดหมวดให้อัตโนมัติ — ถ้ารูปไหนผิดหมวด เปิดรูปแล้วเลือกหมวดใหม่ได้ (หรือเลือกหลายรูปแล้วย้ายทีเดียว)</p>
    {#if !cats.length}
      <div class="empty">ยังไม่มีรูปที่จัดหมวดแล้ว — ไปที่ "คลังรูป" เพิ่มโฟลเดอร์แล้วกด "เริ่มจัดรูป"</div>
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
</style>
