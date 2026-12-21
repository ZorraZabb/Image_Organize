<script>
  import { onMount } from "svelte";
  import { app, refresh } from "./lib/store.svelte.js";
  import { api, duration } from "./lib/api.js";
  import Library from "./views/Library.svelte";
  import Categories from "./views/Categories.svelte";
  import People from "./views/People.svelte";
  import Albums from "./views/Albums.svelte";
  import Browse from "./views/Browse.svelte";
  import Export from "./views/Export.svelte";
  import Search from "./views/Search.svelte";
  import logo from "./assets/logo.png";

  let q = $state("");
  function submitSearch(e) {
    e.preventDefault();
    if (!q.trim()) return;
    app.query = q.trim();
    app.view = "search";
    q = "";
  }

  const nav = [
    { id: "library", label: "คลังรูป & ตั้งค่า", icon: "⌂" },
    { id: "categories", label: "หมวดหมู่", icon: "▦" },
    { id: "people", label: "บุคคล", icon: "☺" },
    { id: "albums", label: "อัลบั้ม", icon: "❐" },
    { id: "all", label: "รูปทั้งหมด", icon: "▤" },
    { id: "duplicates", label: "รูปซ้ำ", icon: "◫" },
    { id: "export", label: "ส่งออกไปโฟลเดอร์", icon: "⇪" },
  ];

  onMount(refresh);

  const phaseText = { download: "ดาวน์โหลดโมเดล", scan: "สแกนโฟลเดอร์", index: "วิเคราะห์รูป", people: "จัดกลุ่มหน้าคน", export: "คัดลอกไฟล์" };
  const jobText = { "search-model": "ดาวน์โหลดตัวค้นหา" };
  let job = $derived(app.job && !app.job.finished ? app.job : null);
  let pct = $derived(job && job.total ? Math.min(100, (100 * job.done) / job.total) : 0);
</script>

<div class="shell">
  <aside>
    <div class="brand">
      <img class="logo" src={logo} alt="" />
      <div><b>Photo Organizer</b><div class="muted small">จัดรูปอัตโนมัติ · ทำงานในเครื่อง</div></div>
    </div>
    <form class="search" onsubmit={submitSearch}>
      <input type="search" placeholder="ค้นรูป เช่น หมาที่ทะเล" bind:value={q} aria-label="ค้นหารูป" />
    </form>
    <nav>
      <button class={[(app.view === "search") && "active"]} onclick={() => (app.view = "search")}><span class="ic">⌕</span>ค้นหา</button>
      {#each nav as n}
        <button class={[(app.view === n.id) && "active"]} onclick={() => (app.view = n.id)}>
          <span class="ic">{n.icon}</span>{n.label}
          {#if n.id === "people" && app.info?.overview.people}<span class="count">{app.info.overview.people}</span>{/if}
          {#if n.id === "duplicates" && app.info?.overview.duplicates}<span class="count">{app.info.overview.duplicates}</span>{/if}
        </button>
      {/each}
    </nav>
    <div class="grow"></div>
    {#if job}
      <div class="jobbox">
        <div class="row"><b class="grow">{jobText[job.job] ?? phaseText[job.phase] ?? job.phase}</b><button class="link small" onclick={api.cancelJob}>ยกเลิก</button></div>
        {#if job.total}
          <div class="bar"><div style="width:{pct}%"></div></div>
          <div class="muted small">
            {#if job.phase === "download"}{(job.done / 1048576).toFixed(0)} / {(job.total / 1048576).toFixed(0)} MB
            {:else}{job.done.toLocaleString()} / {job.total.toLocaleString()}{/if}
            {#if job.eta_secs}· เหลือ ~{duration(job.eta_secs)}{/if}
          </div>
        {:else}
          <div class="bar"><div class="indet"></div></div>
          {#if job.done}<div class="muted small">{job.done.toLocaleString()} ไฟล์</div>{/if}
        {/if}
      </div>
    {:else if app.info}
      <div class="muted small foot">{app.info.overview.photos.toLocaleString()} รูป · CPU{app.info.settings.device === "gpu" ? "+GPU" : ""}</div>
    {/if}
  </aside>

  <main>
    {#if !app.info}
      <div class="empty">กำลังโหลด…</div>
    {:else if app.view === "library"}<Library />
    {:else if app.view === "categories"}<Categories />
    {:else if app.view === "people"}<People />
    {:else if app.view === "albums"}<Albums />
    {:else if app.view === "all"}<Browse title="รูปทั้งหมด" filter={{ kind: "all" }} />
    {:else if app.view === "duplicates"}<Browse title="รูปซ้ำ (ไฟล์เหมือนกันทุกไบต์)" filter={{ kind: "duplicates" }} hint="รูปที่ซ้ำจะเรียงติดกัน — โปรแกรมไม่ลบไฟล์ให้ กด 'เปิดโฟลเดอร์' แล้วลบเองได้" />
    {:else if app.view === "errors"}<Browse title="รูปที่เปิดไม่ได้" filter={{ kind: "errors" }} hint="ไฟล์เสีย หรือเป็นฟอร์แมตที่ยังไม่รองรับ (เช่น ไฟล์ RAW จากกล้อง)" />
    {:else if app.view === "export"}<Export />
    {:else if app.view === "search"}<Search />
    {/if}
  </main>

  {#if app.toast}
    <div class={["toast", (app.toast.error) && "error"]}>{app.toast.text}</div>
  {/if}
</div>

<style>
  .shell { display: grid; grid-template-columns: 232px 1fr; height: 100vh; }
  aside { border-right: 1px solid var(--line); background: var(--panel); display: flex; flex-direction: column; padding: 14px 10px; gap: 14px; }
  .brand { display: flex; gap: 8px; align-items: center; padding: 4px 4px; }
  .logo { width: 30px; height: 30px; flex: none; }
  .search input { width: 100%; box-sizing: border-box; }
  nav { display: flex; flex-direction: column; gap: 2px; }
  nav button { border: none; background: none; text-align: left; display: flex; align-items: center; gap: 10px; padding: 8px 10px; }
  nav button:hover { background: var(--bg); }
  nav button.active { background: var(--accent-soft); color: var(--accent); font-weight: 600; }
  .ic { width: 18px; text-align: center; opacity: .8; }
  .count { margin-left: auto; font-size: 12px; color: var(--muted); }
  .jobbox { display: flex; flex-direction: column; gap: 6px; padding: 10px; border: 1px solid var(--line); border-radius: var(--radius); }
  .indet { width: 30% !important; animation: slide 1.2s infinite ease-in-out; }
  @keyframes slide { from { margin-left: -30%; } to { margin-left: 100%; } }
  .foot { padding: 0 8px; }
  main { overflow: auto; }
  .toast { position: fixed; right: 20px; bottom: 20px; max-width: 520px; padding: 12px 16px; border-radius: var(--radius); background: var(--text); color: var(--bg); box-shadow: 0 6px 24px #0003; z-index: 100; }
  .toast.error { background: var(--danger); color: #fff; }
</style>
