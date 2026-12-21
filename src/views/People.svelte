<script>
  import Icon from "../components/Icon.svelte";
  import { app, act, toast } from "../lib/store.svelte.js";
  import { api, src, personName } from "../lib/api.js";
  import PhotoGrid from "../components/PhotoGrid.svelte";

  let list = $state([]);
  let current = $state(null);
  let tab = $state("photos"); // photos | faces
  let pick = $state(new Set()); // people selected for merge
  let faces = $state([]);
  let faceSel = $state(new Set());
  let ungrouped = $state([]);
  let showUngrouped = $state(false);
  let showHidden = $state(false);
  let editing = $state(null);

  let person = $derived(list.find((p) => p.id === current));
  let named = $derived(list.filter((p) => p.name));
  let unnamed = $derived(list.filter((p) => !p.name));

  $effect(() => {
    app.version;
    api.people(showHidden).then((r) => (list = r));
  });
  $effect(() => {
    app.version;
    if (current && tab === "faces") api.personFaces(current).then((r) => (faces = r));
  });
  $effect(() => {
    app.version;
    if (showUngrouped) api.ungroupedFaces(400).then((r) => (ungrouped = r));
  });

  function openPerson(id) {
    current = id;
    tab = "photos";
    faceSel = new Set();
  }

  async function saveName(p, value) {
    editing = null;
    if ((value ?? "").trim() === (p.name ?? "")) return;
    await act(() => api.renamePerson(p.id, value), "บันทึกชื่อแล้ว");
  }

  async function merge() {
    const ids = [...pick];
    const target = list.find((p) => ids.includes(p.id) && p.name) ?? list.find((p) => p.id === ids[0]);
    if (!confirm(`รวม ${ids.length} กลุ่มเป็น "${personName(target)}"?`)) return;
    await act(() => api.mergePeople(target.id, ids.filter((i) => i !== target.id)), "รวมกลุ่มแล้ว");
    pick = new Set();
  }

  function togglePick(id, e) {
    e.stopPropagation();
    const s = new Set(pick);
    s.has(id) ? s.delete(id) : s.add(id);
    pick = s;
  }

  function toggleFace(id) {
    const s = new Set(faceSel);
    s.has(id) ? s.delete(id) : s.add(id);
    faceSel = s;
  }

  async function moveFaces(e) {
    const v = e.target.value;
    e.target.value = "";
    if (!v) return;
    const ids = [...faceSel];
    if (v === "__remove") {
      await act(() => api.removeFaces(ids), `เอา ${ids.length} หน้าออกแล้ว — โปรแกรมจะไม่จับกลับมาที่คนนี้อีก`);
    } else if (v === "__new") {
      const name = prompt("ชื่อบุคคล (เว้นว่างได้)");
      if (name === null) return;
      await act(() => api.assignFaces(ids, null, name), "สร้างบุคคลใหม่แล้ว");
    } else {
      await act(() => api.assignFaces(ids, +v, null), `ย้าย ${ids.length} หน้าแล้ว`);
    }
    faceSel = new Set();
  }
</script>

{#snippet faceGrid(arr)}
  <div class="faces">
    {#each arr as f (f.id)}
      <button class={["fc", (faceSel.has(f.id)) && "sel"]} onclick={() => toggleFace(f.id)} aria-label="เลือกหน้า">
        <div class="face" style="background-image:url('{src(f.thumb)}')"></div>
      </button>
    {/each}
  </div>
{/snippet}

{#snippet faceActions(removeLabel)}
  {#if faceSel.size}
    <div class="actions card">
      <b>เลือก {faceSel.size} หน้า</b>
      <select onchange={moveFaces}>
        <option value="">ย้ายไปที่…</option>
        {#if removeLabel}<option value="__remove">{removeLabel}</option>{/if}
        <option value="__new">+ คนใหม่…</option>
        {#each list as p}{#if p.id !== current}<option value={p.id}>{personName(p)}</option>{/if}{/each}
      </select>
      <span class="grow"></span>
      <button onclick={() => (faceSel = new Set())}>ยกเลิก</button>
    </div>
  {/if}
{/snippet}

{#snippet personTile(p)}
  <div class={["pt", (pick.has(p.id)) && "picked"]}>
    <button class="facebtn" onclick={() => openPerson(p.id)} aria-label="ดูรูปของ {p.name ?? 'บุคคลนี้'}">
      <div class="face" style="background-image:url('{src(p.cover)}')"></div>
    </button>
    <span class="pick" role="checkbox" aria-checked={pick.has(p.id)} tabindex="0" title="เลือกเพื่อรวมกลุ่ม"
      onclick={(e) => togglePick(p.id, e)} onkeydown={(e) => e.key === " " && togglePick(p.id, e)}><Icon name="check" size={13} /></span>
    {#if editing === p.id}
      <!-- svelte-ignore a11y_autofocus -->
      <input autofocus value={p.name ?? ""} placeholder="พิมพ์ชื่อ"
        onblur={(e) => saveName(p, e.target.value)} onkeydown={(e) => e.key === "Enter" && e.target.blur()} />
    {:else}
      <button class={["name link", (!p.name) && "unnamed"]} onclick={() => (editing = p.id)}>{p.name ?? "+ ตั้งชื่อ"}</button>
    {/if}
    <span class="muted small">{p.photos} รูป</span>
  </div>
{/snippet}

<div class="page">
  {#if person}
    <div class="header">
      <button onclick={() => (current = null)}><Icon name="chevron-left" size={14} /> บุคคล</button>
      <div class="face hdr" style="background-image:url('{src(person.cover)}')"></div>
      <input class="title" value={person.name ?? ""} placeholder="ยังไม่ตั้งชื่อ — พิมพ์ชื่อที่นี่"
        onchange={(e) => saveName(person, e.target.value)} />
      <span class="grow"></span>
      <button onclick={() => act(() => api.hidePerson(person.id, !person.hidden), person.hidden ? "เลิกซ่อนแล้ว" : "ซ่อนแล้ว")}>{person.hidden ? "เลิกซ่อน" : "ซ่อนคนนี้"}</button>
    </div>
    <div class="row tabs">
      <button class={[(tab === "photos") && "on"]} onclick={() => (tab = "photos")}>รูป ({person.photos})</button>
      <button class={[(tab === "faces") && "on"]} onclick={() => { tab = "faces"; faceSel = new Set(); }}>ตรวจใบหน้า</button>
    </div>
    {#if tab === "photos"}
      <PhotoGrid filter={{ kind: "person", value: person.id }} />
    {:else}
      <p class="muted">เลือกหน้าที่ไม่ใช่คนนี้ แล้วกด "ไม่ใช่คนนี้" หรือย้ายไปคนที่ถูกต้อง</p>
      {@render faceActions("ไม่ใช่คนนี้")}
      {@render faceGrid(faces)}
    {/if}
  {:else}
    <div class="header">
      <h1 class="grow">บุคคล</h1>
      {#if pick.size >= 2}<button class="primary" onclick={merge}>รวม {pick.size} กลุ่มเป็นคนเดียวกัน</button>{/if}
      {#if pick.size}<button onclick={() => (pick = new Set())}>ยกเลิกเลือก</button>{/if}
      <label class="small muted"><input type="checkbox" bind:checked={showHidden} /> แสดงที่ซ่อน</label>
    </div>
    <p class="muted">คลิกชื่อเพื่อตั้งชื่อ · ถ้าคนเดียวกันแยกเป็นหลายกลุ่ม ให้ติ๊กวงกลมแล้วกด "รวม" · คลิกที่หน้าเพื่อดูรูปทั้งหมดของคนนั้น</p>

    {#if !list.length}
      <div class="empty">ยังไม่พบบุคคล — ต้องมีหน้าคนเดียวกันอย่างน้อย {app.info.settings.face_min_photos} รูปถึงจะรวมเป็นกลุ่ม</div>
    {/if}
    {#if named.length}
      <h2>ตั้งชื่อแล้ว</h2>
      <div class="people">{#each named as p (p.id)}{@render personTile(p)}{/each}</div>
    {/if}
    {#if unnamed.length}
      <h2>ยังไม่ตั้งชื่อ <span class="muted small">(เรียงตามจำนวนรูป)</span></h2>
      <div class="people">{#each unnamed as p (p.id)}{@render personTile(p)}{/each}</div>
    {/if}

    <div class="row">
      <button class="link" onclick={() => (showUngrouped = !showUngrouped)}>
        <Icon name={showUngrouped ? "chevron-down" : "chevron-right"} size={16} /> หน้าที่ยังไม่ได้จัดกลุ่ม (เจอแค่ไม่กี่รูป หรือโปรแกรมไม่แน่ใจ)
      </button>
    </div>
    {#if showUngrouped}
      {@render faceActions(null)}
      {#if !ungrouped.length}<p class="muted">ไม่มี</p>{/if}
      {@render faceGrid(ungrouped)}
    {/if}
  {/if}
</div>

<style>
  .people { display: grid; grid-template-columns: repeat(auto-fill, minmax(120px, 1fr)); gap: 18px 14px; }
  .pt { position: relative; display: flex; flex-direction: column; align-items: center; gap: 4px; text-align: center; }
  .facebtn { padding: 0; border: 3px solid transparent; border-radius: 50%; width: 100%; background: none; }
  .facebtn:hover { border-color: var(--accent); }
  .pt.picked .facebtn { border-color: var(--accent); }
  .pick { position: absolute; top: 4px; right: 4px; width: 24px; height: 24px; border-radius: 50%; border: 2px solid var(--line);
    background: var(--panel); color: transparent; display: grid; place-items: center; cursor: pointer; font-size: 13px; }
  .pt.picked .pick { background: var(--accent); border-color: var(--accent); color: #fff; }
  .name { font-weight: 600; color: var(--text); max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .name.unnamed { color: var(--accent); font-weight: 400; }
  .pt input { width: 100%; text-align: center; }
  .face.hdr { width: 44px; flex: none; }
  .title { font-size: 18px; font-weight: 600; min-width: 260px; }
  .tabs button { border: none; background: none; padding: 6px 10px; border-bottom: 2px solid transparent; border-radius: 0; }
  .tabs button.on { border-bottom-color: var(--accent); color: var(--accent); font-weight: 600; }
  .faces { display: grid; grid-template-columns: repeat(auto-fill, minmax(84px, 1fr)); gap: 8px; }
  .fc { padding: 2px; border: 3px solid transparent; border-radius: 50%; background: none; }
  .fc.sel { border-color: var(--accent); }
  .actions { position: sticky; top: 0; z-index: 5; display: flex; gap: 10px; align-items: center; padding: 10px 14px; }
</style>
