<script>
  import { onMount } from "svelte";
  import { app, act, refresh } from "./lib/store.svelte.js";
  import { api, duration } from "./lib/api.js";
  import Icon from "./components/Icon.svelte";
  import Welcome from "./views/Welcome.svelte";
  import Folders from "./views/Folders.svelte";
  import Settings from "./views/Settings.svelte";
  import Categories from "./views/Categories.svelte";
  import People from "./views/People.svelte";
  import Albums from "./views/Albums.svelte";
  import Browse from "./views/Browse.svelte";
  import Export from "./views/Export.svelte";
  import Search from "./views/Search.svelte";
  import logo from "./assets/logo.png";

  // Primary destinations: browsing the library.
  const primary = [
    { id: "categories", label: "หมวดหมู่", icon: "grid" },
    { id: "people", label: "บุคคล", icon: "users", count: () => app.info?.overview.people },
    { id: "albums", label: "อัลบั้ม", icon: "album" },
    { id: "all", label: "รูปทั้งหมด", icon: "images" },
  ];
  // Occasional tools, collapsed by default.
  const tools = [
    { id: "duplicates", label: "รูปซ้ำ", icon: "copy", count: () => app.info?.overview.duplicates },
    { id: "export", label: "ส่งออกไปโฟลเดอร์", icon: "export" },
  ];
  // Library management, pinned to the bottom.
  const manage = [
    { id: "folders", label: "โฟลเดอร์รูป", icon: "folder" },
    { id: "settings", label: "ตั้งค่า", icon: "settings" },
  ];

  let toolsOpen = $state(localStorage.getItem("navTools") === "1");
  $effect(() => localStorage.setItem("navTools", toolsOpen ? "1" : "0"));
  // keep the group open while one of its pages is shown
  let toolsShown = $derived(toolsOpen || tools.some((t) => t.id === app.view));

  let q = $state("");
  function submitSearch(e) {
    e.preventDefault();
    if (!q.trim()) return;
    app.query = q.trim();
    app.view = "search";
    q = "";
  }

  onMount(refresh);

  const phaseText = { download: "ดาวน์โหลดโมเดล", scan: "สแกนโฟลเดอร์", index: "วิเคราะห์รูป", people: "จัดกลุ่มใบหน้า", export: "คัดลอกไฟล์" };
  const jobText = { "search-model": "ดาวน์โหลดตัวค้นหา" };
  let job = $derived(app.job && !app.job.finished ? app.job : null);
  let pct = $derived(job && job.total ? Math.min(100, (100 * job.done) / job.total) : 0);
  let ov = $derived(app.info?.overview);
</script>

{#snippet navItem(n)}
  <button class={["nav", app.view === n.id && "active"]} aria-current={app.view === n.id ? "page" : undefined} onclick={() => (app.view = n.id)}>
    <Icon name={n.icon} />{n.label}
    {#if n.count?.()}<span class="count">{n.count().toLocaleString()}</span>{/if}
  </button>
{/snippet}

{#if !app.info}
  <div class="empty">กำลังโหลด…</div>
{:else if app.onboarding}
  <main class="solo"><Welcome /></main>
{:else}
  <div class="shell">
    <aside>
      <div class="brand">
        <img class="logo" src={logo} alt="" />
        <div><b>Photo Organizer</b><div class="muted small">จัดรูปอัตโนมัติ · ทำงานในเครื่อง</div></div>
      </div>

      <form class={["search", app.view === "search" && "active"]} onsubmit={submitSearch} role="search">
        <Icon name="search" size={16} />
        <input type="search" placeholder="ค้นรูป เช่น หมาที่ทะเล" bind:value={q} aria-label="ค้นหารูป" />
      </form>

      <nav aria-label="เมนูหลัก">
        {#each primary as n (n.id)}{@render navItem(n)}{/each}
        <button class="nav group" aria-expanded={toolsShown} onclick={() => (toolsOpen = !toolsShown)}>
          <Icon name={toolsShown ? "chevron-down" : "chevron-right"} size={16} />เพิ่มเติม
        </button>
        {#if toolsShown}
          {#each tools as n (n.id)}{@render navItem(n)}{/each}
        {/if}
      </nav>

      <div class="grow"></div>

      {#if job}
        <div class="status" aria-live="polite">
          <div class="row"><b class="grow">{jobText[job.job] ?? phaseText[job.phase] ?? job.phase}</b><button class="link small" onclick={api.cancelJob}>หยุด</button></div>
          {#if job.total}
            <div class="bar"><div style="width:{pct}%"></div></div>
            <div class="muted small">
              {#if job.phase === "download"}{(job.done / 1048576).toFixed(0)} / {(job.total / 1048576).toFixed(0)} MB
              {:else}{job.done.toLocaleString()} / {job.total.toLocaleString()} รูป{/if}
              {#if job.eta_secs}· เหลือ ~{duration(job.eta_secs)}{/if}
            </div>
          {:else}
            <div class="bar"><div class="indet"></div></div>
          {/if}
        </div>
      {:else if ov.pending && ov.sources.length}
        <div class="status">
          <span class="small">มีรูปที่ยังไม่ได้จัด {ov.pending.toLocaleString()} รูป</span>
          <button class="primary small-btn" onclick={() => act(api.startIndexing)}><Icon name="play" size={12} /> จัดรูปตอนนี้</button>
        </div>
      {/if}

      <nav class="manage" aria-label="จัดการคลังรูป">
        {#each manage as n (n.id)}{@render navItem(n)}{/each}
        <div class="muted small foot">{ov.photos.toLocaleString()} รูป · {ov.sources.length} โฟลเดอร์ · {app.info.settings.device === "gpu" ? "GPU" : "CPU"}</div>
      </nav>
    </aside>

    <main>
      {#if app.view === "folders"}<Folders />
      {:else if app.view === "settings"}<Settings />
      {:else if app.view === "categories"}<Categories />
      {:else if app.view === "people"}<People />
      {:else if app.view === "albums"}<Albums />
      {:else if app.view === "all"}<Browse title="รูปทั้งหมด" filter={{ kind: "all" }} />
      {:else if app.view === "duplicates"}<Browse title="รูปซ้ำ" filter={{ kind: "duplicates" }} empty="ไม่พบรูปซ้ำ"
          hint="ไฟล์ที่เหมือนกันทุกไบต์จะเรียงติดกัน โปรแกรมไม่ลบไฟล์ให้ คลิกรูปแล้วกด &quot;เปิดโฟลเดอร์&quot; เพื่อลบเองได้" />
      {:else if app.view === "errors"}<Browse title="รูปที่เปิดไม่ได้" filter={{ kind: "errors" }} empty="ไม่มีรูปที่เปิดไม่ได้"
          hint="ไฟล์เสีย หรือเป็นฟอร์แมตที่ยังไม่รองรับ เช่น ไฟล์ RAW จากกล้อง" />
      {:else if app.view === "export"}<Export />
      {:else if app.view === "search"}<Search />
      {/if}
    </main>
  </div>
{/if}

{#if app.toast}
  <div class={["toast", app.toast.error && "error"]} role={app.toast.error ? "alert" : "status"}>{app.toast.text}</div>
{/if}

<style>
  .shell { display: grid; grid-template-columns: 240px 1fr; height: 100vh; }
  aside { border-right: 1px solid var(--line); background: var(--panel); display: flex; flex-direction: column; padding: 14px 10px; gap: 12px; overflow-y: auto; }
  .brand { display: flex; gap: 8px; align-items: center; padding: 4px; }
  .logo { width: 30px; height: 30px; flex: none; }
  .search { display: flex; align-items: center; gap: 6px; padding: 0 10px; border: 1px solid var(--line); border-radius: 8px; color: var(--muted); }
  .search:focus-within, .search.active { border-color: var(--accent); color: var(--accent); }
  .search input { border: none; outline: none; padding: 8px 0; flex: 1; background: transparent; }
  nav { display: flex; flex-direction: column; gap: 2px; }
  .nav { border: none; background: none; text-align: left; display: flex; align-items: center; gap: 10px; padding: 0 10px; min-height: 38px; color: var(--text); }
  .nav:hover { background: var(--bg); }
  .nav.active { background: var(--accent-soft); color: var(--accent); font-weight: 600; }
  .nav.group { color: var(--muted); font-size: 13px; margin-top: 6px; }
  .count { margin-left: auto; font-size: 12px; color: var(--muted); font-weight: 400; }
  .manage { border-top: 1px solid var(--line); padding-top: 8px; }
  .foot { padding: 6px 10px 0; }
  .status { display: flex; flex-direction: column; gap: 8px; padding: 10px 12px; border: 1px solid var(--line); border-radius: var(--radius); background: var(--bg); }
  .small-btn { padding: 6px 10px; font-size: 13px; }
  .indet { width: 30% !important; animation: slide 1.2s infinite ease-in-out; }
  @keyframes slide { from { margin-left: -30%; } to { margin-left: 100%; } }
  @media (prefers-reduced-motion: reduce) { .indet { animation: none; width: 100% !important; opacity: .4; } }
  main { overflow: auto; }
  main.solo { height: 100vh; }
  .toast { position: fixed; right: 20px; bottom: 20px; max-width: 520px; padding: 12px 16px; border-radius: var(--radius); background: var(--text); color: var(--bg); box-shadow: 0 6px 24px #0003; z-index: 100; }
  .toast.error { background: var(--danger); color: #fff; }
</style>
