<script>
  import Icon from "../components/Icon.svelte";
  import { untrack } from "svelte";
  import { app, act, toast } from "../lib/store.svelte.js";
  import { api, bytes } from "../lib/api.js";
  import PhotoGrid from "../components/PhotoGrid.svelte";

  let input = $state(app.query);
  let status = $state(null);
  let result = $state(null);
  let searching = $state(false);
  let named = $state([]);

  let downloading = $derived(app.job && !app.job.finished && app.job.job === "search-model");

  $effect(() => {
    app.version; // settings / model install may have changed
    api.searchStatus().then((s) => (status = s), (e) => toast(String(e), true));
    api.people().then((p) => (named = p.filter((x) => x.name).slice(0, 4)));
  });

  // Run the query whenever it changes (sidebar box or this page)
  let ran = "";
  $effect(() => {
    const q = app.query;
    status; // re-run once the text model gets installed
    if (!q || q + JSON.stringify(status) === ran) return;
    ran = q + JSON.stringify(status);
    untrack(() => run(q));
  });

  async function run(q) {
    searching = true;
    try {
      result = await api.search(q);
    } catch (e) {
      toast(String(e), true);
      result = null;
    }
    searching = false;
  }

  function submit(e) {
    e.preventDefault();
    app.query = input.trim();
  }

  function example(q) {
    input = q;
    app.query = q;
  }

  // PhotoGrid pages through the result we already have
  const fetchPage = async (offset, limit) => ({ total: result?.items.length ?? 0, items: result?.items.slice(offset, offset + limit) ?? [] });
  let gridKey = $derived(JSON.stringify([app.query, result?.items.length, result?.items[0]?.id]));
</script>

<div class="page">
  <h1>ค้นหารูป</h1>
  <form class="row" onsubmit={submit}>
    <input class="grow big" type="search" bind:value={input} placeholder="พิมพ์ว่าอยากหาอะไร เช่น หมาที่ทะเล, ใบเสร็จ, อาหารญี่ปุ่น" aria-label="คำค้น" />
    <button class="primary" type="submit" disabled={!input.trim()}>ค้นหา</button>
  </form>

  {#if status && !status.supported}
    <div class="card note">
      ค้นด้วยคำบรรยายใช้ได้กับโหมด <b>"มาตรฐาน"</b> หรือ <b>"แม่นสุด"</b> เท่านั้น (โหมดเร็วเข้าใจภาษาไทยไม่ได้) —
      เปลี่ยนได้ที่หน้า <button class="link" onclick={() => (app.view = "settings")}>ตั้งค่า</button>
      <div class="muted small">ระหว่างนี้ค้นด้วยชื่อคนที่ตั้งไว้ได้</div>
    </div>
  {:else if status && !status.installed}
    <div class="card note row wrap">
      <div class="grow">
        <b>ต้องดาวน์โหลดตัวค้นหาก่อน ({bytes(status.download_bytes)} ครั้งเดียว)</b>
        <div class="muted small">ใช้แปลงคำค้นเป็นภาษาที่โมเดลเข้าใจ ทำงานในเครื่อง ไม่ส่งรูปหรือคำค้นออกไปไหน · ระหว่างนี้ค้นด้วยชื่อคนได้</div>
      </div>
      <button class="primary" disabled={downloading || !!app.info?.job} onclick={() => act(api.installSearch)}>
        {downloading ? "กำลังดาวน์โหลด…" : "ดาวน์โหลด"}
      </button>
    </div>
  {/if}

  {#if !app.query}
    <div class="examples">
      <span class="muted">ลองค้น:</span>
      {#each ["หมาที่ทะเล", "พระอาทิตย์ตก", "อาหารญี่ปุ่น", "ใบเสร็จ", "งานแต่งงาน", "เด็กเล่นน้ำ"] as q}
        <button class="chip" onclick={() => example(q)}>{q}</button>
      {/each}
      {#each named as p}
        <button class="chip" onclick={() => example(`${p.name} ทะเล`)}>{p.name} ทะเล</button>
      {/each}
    </div>
    <p class="muted small">พิมพ์ชื่อคนที่ตั้งไว้ในหน้า "บุคคล" ร่วมกับคำอื่นได้ เช่น "แม่ ทะเล" = รูปที่มีแม่ และเป็นทะเล · ผลจะเรียงจากตรงที่สุดก่อน</p>
  {:else if searching && !result}
    <div class="empty">กำลังค้น… (ครั้งแรกอาจใช้เวลาหลายวินาที)</div>
  {:else if result}
    <div class="row wrap summary">
      {#each result.people as [id, name]}<span class="chip on row" style="gap:4px"><Icon name="user" size={14} />{name}</span>{/each}
      {#if result.text}<span class="chip on">“{result.text}”</span>{/if}
      {#if result.needs_model && result.text}<span class="muted small">ยังไม่ได้ค้นตามคำ "{result.text}" เพราะยังไม่มีตัวค้นหา</span>{/if}
      {#if searching}<span class="muted small">กำลังค้น…</span>{/if}
    </div>
    {#key gridKey}
      <PhotoGrid filter={{ kind: "search", value: gridKey }} fetch={fetchPage} empty="ไม่พบรูปที่ตรงกับคำค้น" />
    {/key}
  {/if}
</div>

<style>
  .big { font-size: 16px; padding: 10px 12px; }
  .note { margin: 12px 0; display: flex; gap: 12px; align-items: center; }
  .examples { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin: 16px 0 8px; }
  .chip { border-radius: 999px; padding: 4px 12px; }
  .chip.on { background: var(--accent-soft); color: var(--accent); border: 1px solid transparent; }
  .summary { gap: 8px; margin: 12px 0 8px; align-items: center; }
</style>
