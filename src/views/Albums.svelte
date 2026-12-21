<script>
  import Icon from "../components/Icon.svelte";
  import { app, act } from "../lib/store.svelte.js";
  import { api, src } from "../lib/api.js";
  import PhotoGrid from "../components/PhotoGrid.svelte";

  let list = $state([]);
  let current = $state(null);
  let album = $derived(list.find((a) => a.id === current));

  $effect(() => {
    app.version;
    api.albums().then((r) => (list = r));
  });

  async function create() {
    const n = prompt("ชื่ออัลบั้มใหม่");
    if (n?.trim()) current = await act(() => api.createAlbum(n), `สร้างอัลบั้ม "${n}" แล้ว`);
  }
</script>

<div class="page">
  {#if album}
    <div class="header">
      <button onclick={() => (current = null)}><Icon name="chevron-left" size={14} /> อัลบั้ม</button>
      <h1 class="grow">{album.name}</h1>
      <button onclick={() => { const n = prompt("ชื่ออัลบั้ม", album.name); if (n?.trim()) act(() => api.renameAlbum(album.id, n), "เปลี่ยนชื่อแล้ว"); }}>เปลี่ยนชื่อ</button>
      <button class="danger" onclick={() => confirm(`ลบอัลบั้ม "${album.name}"?\n(รูปจริงไม่ถูกลบ)`) && act(() => api.deleteAlbum(album.id), "ลบอัลบั้มแล้ว").then(() => (current = null))}>ลบอัลบั้ม</button>
    </div>
    <PhotoGrid filter={{ kind: "album", value: album.id }} albumId={album.id} empty="อัลบั้มว่าง — เลือกรูปจากหน้าอื่นแล้วกด 'เพิ่มเข้าอัลบั้ม'" />
  {:else}
    <div class="header"><h1 class="grow">อัลบั้ม</h1><button class="primary" onclick={create}><Icon name="plus" size={14} /> อัลบั้มใหม่</button></div>
    <p class="muted">อัลบั้มเป็นแค่ "รายการ" ในโปรแกรม ไม่ได้ย้ายไฟล์ — ถ้าอยากได้เป็นโฟลเดอร์จริงใช้เมนู "ส่งออกไปโฟลเดอร์"</p>
    {#if !list.length}<div class="empty">ยังไม่มีอัลบั้ม<br /><span class="small">กด "อัลบั้มใหม่" หรือเลือกรูปจากหน้าใดก็ได้แล้วเลือก "เพิ่มเข้าอัลบั้ม"</span></div>{/if}
    <div class="tiles">
      {#each list as a (a.id)}
        <button class="tile" onclick={() => (current = a.id)}>
          <div class="img" style="background-image:url('{src(a.cover)}')"></div>
          <div class="meta"><b>{a.name}</b><span class="muted small">{a.count.toLocaleString()}</span></div>
        </button>
      {/each}
    </div>
  {/if}
</div>
