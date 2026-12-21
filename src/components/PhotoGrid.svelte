<script>
  import Icon from "./Icon.svelte";
  import { untrack } from "svelte";
  import { app, act, toast } from "../lib/store.svelte.js";
  import { api, src } from "../lib/api.js";
  import Viewer from "./Viewer.svelte";

  /** filter: {kind, value}; albumId: show "remove from album";
   *  fetch(offset, limit) -> {total, items} replaces the default photo query (e.g. search results) */
  let { filter, albumId = null, empty = "ไม่มีรูป", fetch = null } = $props();
  const get = (offset, limit) => (fetch ? fetch(offset, limit) : api.photos(filter, offset, limit));

  const PAGE = 240;
  let items = $state([]);
  let total = $state(0);
  let loading = $state(false);
  let selected = $state(new Set());
  let open = $state(-1);
  let albums = $state([]);
  let sentinel = $state();

  let key = $derived(JSON.stringify(filter));
  let lastKey = "";

  async function load(reset) {
    loading = true;
    try {
      const want = reset ? PAGE : Math.max(items.length, PAGE);
      const r = await get(0, want);
      total = r.total;
      items = r.items;
    } catch (e) {
      toast(String(e), true);
    }
    loading = false;
  }

  async function more() {
    if (loading || items.length >= total) return;
    loading = true;
    const r = await get(items.length, PAGE);
    items = [...items, ...r.items];
    total = r.total;
    loading = false;
  }

  $effect(() => {
    app.version; // reload in place after edits / while indexing
    const reset = key !== lastKey;
    lastKey = key;
    // load() reads `items`; don't let that make this effect re-run forever
    untrack(() => {
      if (reset) selected = new Set();
      load(reset);
    });
  });

  $effect(() => {
    if (!sentinel) return;
    const io = new IntersectionObserver((e) => e[0].isIntersecting && more(), { rootMargin: "800px" });
    io.observe(sentinel);
    return () => io.disconnect();
  });

  function toggle(id, e) {
    e?.stopPropagation();
    const s = new Set(selected);
    s.has(id) ? s.delete(id) : s.add(id);
    selected = s;
  }

  function click(i, e) {
    if (selected.size || e.ctrlKey || e.metaKey || e.shiftKey) toggle(items[i].id);
    else open = i;
  }

  async function loadAlbums() {
    albums = await api.albums();
  }

  async function moveTo(e) {
    const key = e.target.value;
    e.target.value = "";
    if (!key) return;
    await act(() => api.setPhotoCategory([...selected], key === "__auto" ? null : key), `ย้าย ${selected.size} รูปแล้ว`);
    selected = new Set();
  }

  async function toAlbum(e) {
    const v = e.target.value;
    e.target.value = "";
    if (!v) return;
    const ids = [...selected];
    if (v === "__new") {
      const name = prompt("ชื่ออัลบั้มใหม่");
      if (!name?.trim()) return;
      await act(() => api.createAlbum(name, ids), `สร้างอัลบั้ม "${name}" แล้ว`);
    } else {
      await act(() => api.albumAdd(+v, ids), `เพิ่ม ${ids.length} รูปเข้าอัลบั้มแล้ว`);
    }
    selected = new Set();
  }
</script>

{#if selected.size}
  <div class="actions card">
    <b>เลือก {selected.size} รูป</b>
    <select onchange={moveTo}>
      <option value="">ย้ายไปหมวด…</option>
      {#each app.categories as c}<option value={c.key}>{c.name}</option>{/each}
      <option value="__auto">ให้โปรแกรมจัดเอง</option>
    </select>
    <select onfocus={loadAlbums} onchange={toAlbum}>
      <option value="">เพิ่มเข้าอัลบั้ม…</option>
      <option value="__new">+ อัลบั้มใหม่…</option>
      {#each albums as a}<option value={a.id}>{a.name}</option>{/each}
    </select>
    {#if albumId}
      <button class="danger" onclick={async () => { await act(() => api.albumRemove(albumId, [...selected]), "เอาออกจากอัลบั้มแล้ว"); selected = new Set(); }}>เอาออกจากอัลบั้ม</button>
    {/if}
    <span class="grow"></span>
    <button class="link" onclick={() => (selected = new Set(items.map((i) => i.id)))}>เลือกทั้งหมดที่โหลด</button>
    <button onclick={() => (selected = new Set())}>ยกเลิก</button>
  </div>
{/if}

<div class="muted small">{total.toLocaleString()} รูป {#if !selected.size && total}· กด Ctrl/⌘ + คลิก หรือวงกลมมุมรูปเพื่อเลือกหลายรูป{/if}</div>

{#if !items.length && !loading}
  <div class="empty">{empty}</div>
{/if}

<div class="grid">
  {#each items as p, i (p.id)}
    <button class={["ph", (selected.has(p.id)) && "sel"]} onclick={(e) => click(i, e)} title={p.path}>
      {#if p.thumb}<img src={src(p.thumb)} alt="" loading="lazy" />{:else}<div class="noimg">…</div>{/if}
      <span class="check" role="checkbox" aria-checked={selected.has(p.id)} tabindex="-1" onclick={(e) => toggle(p.id, e)} onkeydown={() => {}}><Icon name="check" size={13} /></span>
    </button>
  {/each}
</div>
<div bind:this={sentinel} class="sentinel">{#if loading}<span class="muted small">กำลังโหลด…</span>{/if}</div>

{#if open >= 0 && items[open]}
  <Viewer {items} bind:index={open} onclose={() => (open = -1)} />
{/if}

<style>
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 6px; }
  .ph { position: relative; padding: 0; border: 2px solid transparent; border-radius: 6px; overflow: hidden; aspect-ratio: 1; background: var(--line); }
  .ph img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .ph.sel { border-color: var(--accent); }
  .ph.sel img { opacity: .8; transform: scale(.94); border-radius: 4px; }
  .noimg { display: grid; place-items: center; height: 100%; color: var(--muted); }
  .check { position: absolute; top: 6px; left: 6px; width: 22px; height: 22px; border-radius: 50%; border: 2px solid #fff;
    background: #0004; color: transparent; display: grid; place-items: center; font-size: 13px; opacity: 0; transition: opacity .1s; }
  .ph:hover .check, .ph.sel .check { opacity: 1; }
  .ph.sel .check { background: var(--accent); border-color: var(--accent); color: #fff; }
  .actions { position: sticky; top: 0; z-index: 5; display: flex; gap: 10px; align-items: center; padding: 10px 14px; flex-wrap: wrap; }
  .sentinel { height: 40px; display: grid; place-items: center; }
</style>
