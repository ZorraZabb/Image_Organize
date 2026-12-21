<script>
  import { app, act, toast } from "../lib/store.svelte.js";
  import { api, pickFolder } from "../lib/api.js";
  import Icon from "../components/Icon.svelte";
  import PresetPicker from "../components/PresetPicker.svelte";
  import logo from "../assets/logo.png";

  let ov = $derived(app.info.overview);
  let s = $derived(app.info.settings);
  let starting = $state(false);

  async function addFolder() {
    const p = await pickFolder("เลือกโฟลเดอร์รูป");
    if (p) await act(() => api.addSource(p));
  }

  async function start() {
    starting = true;
    try {
      await api.startIndexing();
      app.view = "categories";
      app.onboarding = false;
    } catch (e) {
      toast(String(e), true);
    }
    starting = false;
  }

  function skip() {
    app.onboarding = false;
    app.view = "folders";
  }
</script>

<div class="welcome">
  <div class="intro">
    <img src={logo} alt="" width="64" height="64" />
    <h1>จัดรูปอัตโนมัติ ในเครื่องของคุณ</h1>
    <p class="muted">แยกหมวด จัดกลุ่มใบหน้า และค้นหารูปด้วยคำ — โดยไม่ย้ายหรือแก้ไขไฟล์ต้นฉบับ</p>
  </div>

  <ol class="steps">
    <li class="card">
      <span class={["num", ov.sources.length && "done"]}>{#if ov.sources.length}<Icon name="check" size={16} />{:else}1{/if}</span>
      <div class="body stack">
        <div><h2>เลือกโฟลเดอร์ที่เก็บรูป</h2><p class="muted small">เลือกได้หลายโฟลเดอร์ รวมโฟลเดอร์ย่อยทั้งหมด</p></div>
        {#each ov.sources as src (src.id)}
          <div class="row folder"><Icon name="folder" /><span class="grow path" title={src.path}>{src.path}</span>
            <button class="link danger" onclick={() => act(() => api.removeSource(src.id))}>เอาออก</button></div>
        {/each}
        <div><button class={[!ov.sources.length && "primary"]} onclick={addFolder}><Icon name="plus" size={14} /> {ov.sources.length ? "เพิ่มอีกโฟลเดอร์" : "เลือกโฟลเดอร์"}</button></div>
      </div>
    </li>

    <li class="card">
      <span class="num">2</span>
      <div class="body stack">
        <div><h2>เลือกความแม่นยำ</h2><p class="muted small">แนะนำ "มาตรฐาน" สำหรับคอมพิวเตอร์ทั่วไป เปลี่ยนภายหลังได้ในหน้าตั้งค่า</p></div>
        <PresetPicker onpick={(p) => act(() => api.saveSettings({ ...s, clip_model: p.clip, face_model: p.face }))} />
      </div>
    </li>

    <li class="card">
      <span class="num">3</span>
      <div class="body stack">
        <div><h2>เริ่มจัดรูป</h2><p class="muted small">ครั้งแรกจะดาวน์โหลดโมเดลก่อน จากนั้นใช้เวลาประมาณ 4–5 นาทีต่อ 1,000 รูป ระหว่างนี้ดูรูปที่จัดเสร็จแล้วได้เลย</p></div>
        <div><button class="primary big" disabled={!ov.sources.length || starting} onclick={start}><Icon name="play" size={14} /> เริ่มจัดรูป</button></div>
      </div>
    </li>
  </ol>

  <p class="foot muted small row"><Icon name="lock" size={14} /> ประมวลผลในเครื่องนี้ทั้งหมด รูปไม่ถูกส่งออกไปที่ใด
    <span class="grow"></span><button class="link small" onclick={skip}>ข้ามไปก่อน</button></p>
</div>

<style>
  .welcome { max-width: 760px; margin: 0 auto; padding: 40px 24px; display: flex; flex-direction: column; gap: 24px; }
  .intro { text-align: center; display: flex; flex-direction: column; align-items: center; gap: 8px; }
  .intro h1 { font-size: 24px; margin-top: 8px; }
  .steps { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 12px; }
  .steps li { display: flex; gap: 16px; align-items: flex-start; }
  .body { flex: 1; min-width: 0; }
  .num { flex: none; width: 30px; height: 30px; border-radius: 50%; display: grid; place-items: center; font-weight: 600;
    background: var(--accent-soft); color: var(--accent); }
  .num.done { background: var(--ok); color: #fff; }
  .folder { padding: 6px 10px; border-radius: 8px; background: var(--bg); }
  .path { font-family: ui-monospace, monospace; font-size: 13px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .big { padding: 10px 20px; font-size: 15px; }
  .foot { gap: 6px; }
</style>
