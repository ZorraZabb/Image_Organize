<script>
  import { app, act } from "../lib/store.svelte.js";
  import { api } from "../lib/api.js";
  import Icon from "../components/Icon.svelte";
  import PresetPicker from "../components/PresetPicker.svelte";

  let info = $derived(app.info);
  let s = $derived(info.settings);
  let busy = $derived(!!info.job || (app.job && !app.job.finished));

  async function save(patch, msg) {
    await act(() => api.saveSettings({ ...s, ...patch }), msg);
  }

  // face grouping strictness, shown as 5 steps (strict -> loose)
  const levels = [0.4, 0.45, 0.5, 0.55, 0.6];
  let level = $derived(levels.reduce((b, v, i) => (Math.abs(v - s.face_distance) < Math.abs(levels[b] - s.face_distance) ? i : b), 0));
</script>

<div class="page narrow">
  <h1>ตั้งค่า</h1>
  {#if busy}<p class="note small">กำลังจัดรูปอยู่ — เปลี่ยนการตั้งค่าได้เมื่อทำเสร็จหรือกดหยุด</p>{/if}

  <section class="card stack">
    <div>
      <h2>ความแม่นยำ</h2>
      <p class="muted small">เปลี่ยนแล้วรูปทั้งหมดจะถูกวิเคราะห์ใหม่ (ชื่อบุคคล อัลบั้ม และหมวดที่แก้เองยังอยู่ครบ)</p>
    </div>
    <PresetPicker disabled={busy} onpick={(p) => save({ clip_model: p.clip, face_model: p.face }, `ใช้โหมด "${p.th}" แล้ว — ไปที่ "โฟลเดอร์รูป" แล้วกดจัดรูปเพื่อวิเคราะห์ใหม่`)} />
    <label class="row wrap">
      <span class="grow">ประมวลผลด้วย</span>
      <select value={s.device} disabled={busy} onchange={(e) => save({ device: e.target.value })}>
        <option value="cpu">CPU (ใช้ได้ทุกเครื่อง)</option>
        <option value="gpu" disabled={!info.gpu_backends.length}>
          GPU {info.gpu_backends.length ? `(${info.gpu_backends.join(", ")})` : "— เวอร์ชันนี้ไม่รองรับ"}
        </option>
      </select>
    </label>
  </section>

  <section class="card stack">
    <div>
      <h2>การจัดกลุ่มใบหน้า</h2>
      <p class="muted small">ถ้าคนเดียวกันถูกแยกเป็นหลายกลุ่ม ให้เลื่อนไปทาง "รวมง่าย" · ถ้าคนละคนถูกรวมกัน ให้เลื่อนไปทาง "แยกละเอียด" แล้วกด "จัดกลุ่มใหม่"</p>
    </div>
    <div class="row">
      <span class="small muted">แยกละเอียด</span>
      <input class="grow" type="range" min="0" max="4" step="1" value={level} disabled={busy} aria-label="ความเข้มงวดในการจัดกลุ่มใบหน้า"
        onchange={(e) => save({ face_distance: levels[+e.target.value] })} />
      <span class="small muted">รวมง่าย</span>
    </div>
    <div class="row wrap">
      <label class="grow small">สร้างกลุ่มบุคคลเมื่อพบหน้าเดียวกันอย่างน้อย
        <select value={s.face_min_photos} disabled={busy} onchange={(e) => save({ face_min_photos: +e.target.value })}>
          {#each [2, 3, 4, 5] as n}<option value={n}>{n}</option>{/each}
        </select> รูป</label>
      <button disabled={busy} onclick={() => act(api.regroupPeople)}>จัดกลุ่มใหม่</button>
    </div>
    <p class="muted small">ชื่อที่ตั้งไว้และใบหน้าที่แก้ด้วยมือจะไม่หายเมื่อจัดกลุ่มใหม่</p>
  </section>

  <section class="card stack privacy">
    <h2 class="row"><Icon name="lock" /> ความเป็นส่วนตัว</h2>
    <p class="small">ทุกอย่างประมวลผลในเครื่องนี้ รูปและคำค้นไม่ถูกส่งออกไปที่ใด อินเทอร์เน็ตใช้เฉพาะตอนดาวน์โหลดโมเดลครั้งแรกจาก Hugging Face</p>
    <p class="small">ข้อมูลของโปรแกรม (ฐานข้อมูลและภาพย่อ): <button class="link" onclick={() => api.openPath(info.data_dir)}>{info.data_dir}</button></p>
    <p class="small muted">โมเดลจดจำใบหน้า InsightFace อนุญาตให้ใช้งานส่วนบุคคลและไม่ใช่เชิงพาณิชย์เท่านั้น</p>
  </section>
</div>

<style>
  .narrow { max-width: 900px; }
  .note { padding: 10px 14px; border-radius: var(--radius); background: var(--accent-soft); color: var(--accent); }
  .privacy h2 { gap: 8px; }
</style>
