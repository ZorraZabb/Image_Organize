import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";

export const api = {
  state: () => invoke("get_state"),
  saveSettings: (settings) => invoke("save_settings", { settings }),
  addSource: (path) => invoke("add_source", { path }),
  removeSource: (id) => invoke("remove_source", { id }),
  startIndexing: () => invoke("start_indexing"),
  cancelJob: () => invoke("cancel_job"),
  regroupPeople: () => invoke("regroup_people"),

  categories: () => invoke("categories"),
  renameCategory: (key, name) => invoke("rename_category", { key, name }),
  hideCategory: (key, hidden) => invoke("hide_category", { key, hidden }),
  setPhotoCategory: (photoIds, key) => invoke("set_photo_category", { photoIds, key }),

  photos: (filter, offset, limit) => invoke("photos", { filter, offset, limit }),
  photo: (id) => invoke("photo_detail", { id }),
  reveal: (path) => invoke("reveal", { path }),
  openPath: (path) => invoke("open_path", { path }),

  people: (includeHidden = false) => invoke("people_list", { includeHidden }),
  personFaces: (id) => invoke("person_faces", { id }),
  ungroupedFaces: (limit = 300) => invoke("ungrouped_faces", { limit }),
  renamePerson: (id, name) => invoke("rename_person", { id, name }),
  mergePeople: (into, from) => invoke("merge_people", { into, from }),
  removeFaces: (faceIds) => invoke("remove_faces", { faceIds }),
  assignFaces: (faceIds, person, name) => invoke("assign_faces", { faceIds, person, name }),
  hidePerson: (id, hidden) => invoke("hide_person", { id, hidden }),

  albums: () => invoke("albums"),
  createAlbum: (name, photoIds = []) => invoke("create_album", { name, photoIds }),
  renameAlbum: (id, name) => invoke("rename_album", { id, name }),
  deleteAlbum: (id) => invoke("delete_album", { id }),
  albumAdd: (id, photoIds) => invoke("album_add", { id, photoIds }),
  albumRemove: (id, photoIds) => invoke("album_remove", { id, photoIds }),

  exportPreview: (req) => invoke("export_preview", { req }),
  exportRun: (req) => invoke("export_run", { req }),

  searchStatus: () => invoke("search_status"),
  installSearch: () => invoke("install_search"),
  search: (query, limit = 600) => invoke("search", { query, limit }),
};

export const onJob = (cb) => listen("job", (e) => cb(e.payload));
export const pickFolder = (title) => open({ directory: true, multiple: false, title });
export const src = (path) => (path ? convertFileSrc(path) : "");

export const filters = {
  all: () => ({ kind: "all" }),
  category: (key) => ({ kind: "category", value: key }),
  person: (id) => ({ kind: "person", value: id }),
  album: (id) => ({ kind: "album", value: id }),
  duplicates: () => ({ kind: "duplicates" }),
  errors: () => ({ kind: "errors" }),
};

export function bytes(n) {
  if (!n) return "0 B";
  const u = ["B", "KB", "MB", "GB", "TB"];
  const i = Math.min(u.length - 1, Math.floor(Math.log(n) / Math.log(1024)));
  return `${(n / 1024 ** i).toFixed(i > 1 ? 1 : 0)} ${u[i]}`;
}

export function duration(s) {
  if (s == null) return "";
  if (s < 60) return `${s} วินาที`;
  if (s < 3600) return `${Math.round(s / 60)} นาที`;
  return `${Math.floor(s / 3600)} ชม. ${Math.round((s % 3600) / 60)} นาที`;
}

export const personName = (p) => p?.name || `ยังไม่ตั้งชื่อ #${p?.id}`;
