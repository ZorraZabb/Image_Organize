<script>
  import Icon from "./Icon.svelte";
  import { app, act, categoryName } from "../lib/store.svelte.js";
  import { api, src, bytes, personName } from "../lib/api.js";

  let { items, index = $bindable(), onclose } = $props();
  let d = $state(null);
  let people = $state([]);
  let showBoxes = $state(true);
  let img = $state();
  let natural = $state({ w: 1, h: 1, cw: 1, ch: 1 });

  let item = $derived(items[index]);
  let sx = $derived(natural.cw / natural.w);
  let sy = $derived(natural.ch / natural.h);

  $effect(() => {
    const id = item.id;
    app.version;
    api.photo(id).then((r) => (d = r));
  });
  $effect(() => {
    api.people(false).then((r) => (people = r));
  });

  function key(e) {
    if (e.key === "Escape") onclose();
    if (e.key === "ArrowRight" && index < items.length - 1) index++;
    if (e.key === "ArrowLeft" && index > 0) index--;
  }

  function measure() {
    if (img) natural = { w: d?.width ?? img.naturalWidth, h: d?.height ?? img.naturalHeight, cw: img.clientWidth, ch: img.clientHeight };
  }

  async function nameFace(f, e) {
    const v = e.target.value;
    e.target.value = "";
    if (v === "") return;
    if (v === "__remove") return act(() => api.removeFaces([f.id]), "เอาหน้านี้ออกแล้ว");
    if (v === "__new") {
      const name = prompt("ชื่อบุคคล");
      if (!name?.trim()) return;
      return act(() => api.assignFaces([f.id], null, name), `เพิ่ม "${name}" แล้ว`);
    }
    await act(() => api.assignFaces([f.id], +v, null), "บันทึกแล้ว");
  }
</script>

<svelte:window onkeydown={key} onresize={measure} />

<div class="overlay" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="stage">
    <div class="imgwrap">
      <img bind:this={img} src={src(item.view)} alt="" onload={measure} onerror={(e) => (e.target.src = src(item.thumb))} />
      {#if d && showBoxes}
        {#each d.faces as f}
          <div class="box" style="left:{f.bbox[0] * sx}px;top:{f.bbox[1] * sy}px;width:{(f.bbox[2] - f.bbox[0]) * sx}px;height:{(f.bbox[3] - f.bbox[1]) * sy}px">
            <span>{f.person_name ?? (f.person_id ? `#${f.person_id}` : "?")}</span>
          </div>
        {/each}
      {/if}
    </div>
    {#if index > 0}<button class="nav prev" onclick={() => index--} aria-label="รูปก่อนหน้า"><Icon name="chevron-left" size={28} /></button>{/if}
    {#if index < items.length - 1}<button class="nav next" onclick={() => index++} aria-label="รูปถัดไป"><Icon name="chevron-right" size={28} /></button>{/if}
  </div>

  <aside class="side stack">
    <div class="row"><b class="grow">{index + 1} / {items.length}</b><button onclick={onclose}><Icon name="x" size={14} /> ปิด</button></div>
    {#if d}
      <div class="stack small">
        <div class="path">{d.path}</div>
        <div class="row wrap muted">
          {#if d.taken_at}<span class="row" style="gap:4px"><Icon name="calendar" size={14} />{d.taken_at}</span>{/if}
          {#if d.width}<span>{d.width}×{d.height}</span>{/if}
          <span>{bytes(d.size)}</span>
          {#if d.camera}<span class="row" style="gap:4px"><Icon name="camera" size={14} />{d.camera}</span>{/if}
        </div>
        <div class="row">
          <button onclick={() => api.openPath(d.path)}>เปิดรูป</button>
          <button onclick={() => api.reveal(d.path)}>เปิดโฟลเดอร์</button>
        </div>
      </div>

      <div class="stack">
        <b>หมวดหมู่</b>
        <select value={d.category ?? ""} onchange={(e) => act(() => api.setPhotoCategory([d.id], e.target.value || null), "ย้ายหมวดแล้ว")}>
          {#each app.categories as c}<option value={c.key}>{c.name}</option>{/each}
          <option value="">ให้โปรแกรมจัดเอง</option>
        </select>
        <span class="muted small">
          {d.overridden ? "จัดด้วยมือ" : `จัดอัตโนมัติ · มั่นใจ ${Math.round((d.confidence ?? 0) * 100)}%`}
        </span>
      </div>

      <div class="stack">
        <div class="row"><b class="grow">ใบหน้า ({d.faces.length})</b>
          {#if d.faces.length}<label class="small"><input type="checkbox" bind:checked={showBoxes} /> แสดงกรอบ</label>{/if}</div>
        {#each d.faces as f}
          <div class="row">
            <div class="face sm" style="background-image:url('{src(f.thumb)}')"></div>
            <span class="grow">{f.person_id ? (f.person_name ?? `ยังไม่ตั้งชื่อ #${f.person_id}`) : "ยังไม่ระบุ"}</span>
            <select onchange={(e) => nameFace(f, e)}>
              <option value="">แก้…</option>
              <option value="__new">+ คนใหม่…</option>
              {#each people as p}{#if p.id !== f.person_id}<option value={p.id}>{personName(p)}</option>{/if}{/each}
              {#if f.person_id}<option value="__remove">ไม่ใช่คนนี้</option>{/if}
            </select>
          </div>
        {/each}
      </div>
    {/if}
  </aside>
</div>

<style>
  .overlay { position: fixed; inset: 0; background: #000d; z-index: 50; display: grid; grid-template-columns: 1fr 300px; }
  .stage { position: relative; display: grid; place-items: center; overflow: hidden; padding: 16px; }
  .imgwrap { position: relative; max-width: 100%; max-height: calc(100vh - 32px); }
  .imgwrap img { display: block; max-width: 100%; max-height: calc(100vh - 32px); object-fit: contain; }
  .box { position: absolute; border: 2px solid #ffd54a; border-radius: 4px; pointer-events: none; }
  .box span { position: absolute; top: 100%; left: -2px; background: #ffd54a; color: #000; font-size: 11px; padding: 1px 5px; border-radius: 0 0 4px 4px; white-space: nowrap; }
  .nav { position: absolute; top: 50%; transform: translateY(-50%); font-size: 32px; background: #0006; color: #fff; border: none; width: 44px; height: 64px; }
  .prev { left: 8px; } .next { right: 8px; }
  .side { background: var(--panel); padding: 16px; overflow: auto; }
  .path { font-family: ui-monospace, monospace; word-break: break-all; }
  .face.sm { width: 36px; flex: none; }
  select { max-width: 130px; }
</style>
