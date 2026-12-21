//! Turning face embeddings into "people", and the user's corrections.
//!
//! Rules that keep user edits safe across re-runs:
//! * faces the user placed (`confirmed=1`) are never moved automatically;
//! * a face the user removed from a person (`rejected_person`) is never put back there;
//! * named people are never deleted by re-clustering.

use std::collections::HashMap;

use anyhow::Result;
use rusqlite::{params, Connection};

use crate::cluster::{dbscan, nearest_label, NOISE};
use crate::db::Settings;
use crate::vecmath::from_bytes;

struct FaceRow {
    id: i64,
    emb: Vec<f32>,
    person: Option<i64>,
    rejected: Option<i64>,
}

fn load_faces(c: &Connection, st: &Settings) -> Result<Vec<FaceRow>> {
    let mut q = c.prepare(
        "SELECT f.id, f.emb, f.person_id, f.rejected_person FROM faces f JOIN photos p ON p.id=f.photo_id
         WHERE f.model=?1 AND p.missing=0 AND f.min_side >= ?2",
    )?;
    let rows = q
        .query_map(params![st.face_model, st.face_min_size], |r| {
            Ok(FaceRow { id: r.get(0)?, emb: from_bytes(&r.get::<_, Vec<u8>>(1)?), person: r.get(2)?, rejected: r.get(3)? })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

#[derive(Debug, Default, serde::Serialize)]
pub struct ClusterResult {
    pub attached: usize,
    pub new_people: usize,
    pub ungrouped: usize,
}

/// After switching face models, new detections inherit the person / user
/// decisions of the old-model face at the same spot (IoU > 0.5), and old-model
/// faces are dropped for photos the new model has processed.
fn migrate_from_other_models(c: &mut Connection, st: &Settings) -> Result<usize> {
    let other: i64 = c.query_row("SELECT COUNT(*) FROM faces WHERE model<>?1", [&st.face_model], |r| r.get(0))?;
    if other == 0 {
        return Ok(0);
    }
    type Row = (i64, i64, [f64; 4], Option<i64>, bool, Option<i64>);
    let read = |c: &Connection, sql: &str| -> Result<Vec<Row>> {
        let mut q = c.prepare(sql)?;
        let v = q
            .query_map([&st.face_model], |r| {
                Ok((r.get(0)?, r.get(1)?, [r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?], r.get(6)?, r.get(7)?, r.get(8)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(v)
    };
    let new = read(c, "SELECT id, photo_id, x1, y1, x2, y2, person_id, confirmed, rejected_person FROM faces WHERE model=?1 AND person_id IS NULL")?;
    let old = read(
        c,
        "SELECT f.id, f.photo_id, f.x1, f.y1, f.x2, f.y2, f.person_id, f.confirmed, f.rejected_person FROM faces f
         WHERE f.model<>?1 AND (f.person_id IS NOT NULL OR f.rejected_person IS NOT NULL)
           AND EXISTS(SELECT 1 FROM face_done d WHERE d.photo_id=f.photo_id AND d.model=?1)",
    )?;
    let mut by_photo: HashMap<i64, Vec<&Row>> = HashMap::new();
    for o in &old {
        by_photo.entry(o.1).or_default().push(o);
    }
    let iou = |a: &[f64; 4], b: &[f64; 4]| {
        let iw = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
        let ih = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
        let i = iw * ih;
        i / ((a[2] - a[0]) * (a[3] - a[1]) + (b[2] - b[0]) * (b[3] - b[1]) - i).max(1e-6)
    };
    let tx = c.transaction()?;
    let mut moved = 0;
    for n in &new {
        let Some(cands) = by_photo.get(&n.1) else { continue };
        if let Some(o) = cands.iter().filter(|o| iou(&n.2, &o.2) > 0.5).max_by(|a, b| iou(&n.2, &a.2).total_cmp(&iou(&n.2, &b.2))) {
            tx.execute(
                "UPDATE faces SET person_id=?2, confirmed=?3, rejected_person=?4 WHERE id=?1",
                params![n.0, o.3, o.4, o.5],
            )?;
            moved += 1;
        }
    }
    tx.execute(
        "DELETE FROM faces WHERE model<>?1 AND EXISTS(SELECT 1 FROM face_done d WHERE d.photo_id=faces.photo_id AND d.model=?1)",
        [&st.face_model],
    )?;
    tx.commit()?;
    Ok(moved)
}

/// Attach new faces to existing people, then group the rest into new people.
pub fn update(c: &mut Connection, st: &Settings) -> Result<ClusterResult> {
    migrate_from_other_models(c, st)?;
    let faces = load_faces(c, st)?;
    let mut res = ClusterResult::default();
    let tx = c.transaction()?;

    // 1. nearest assigned face within threshold -> same person
    let refs: Vec<(Vec<f32>, i64)> = faces.iter().filter_map(|f| f.person.map(|p| (f.emb.clone(), p))).collect();
    let pending: Vec<&FaceRow> = faces.iter().filter(|f| f.person.is_none()).collect();
    let q: Vec<Vec<f32>> = pending.iter().map(|f| f.emb.clone()).collect();
    let near = if refs.is_empty() { vec![None; q.len()] } else { nearest_label(&q, &refs, st.face_distance) };
    let mut leftover = Vec::new();
    for (f, n) in pending.iter().zip(near) {
        match n {
            Some((p, _)) if Some(p) != f.rejected => {
                tx.execute("UPDATE faces SET person_id=?2 WHERE id=?1", params![f.id, p])?;
                res.attached += 1;
            }
            _ => leftover.push(*f),
        }
    }

    // 2. DBSCAN over what is left -> new (unnamed) people
    let embs: Vec<Vec<f32>> = leftover.iter().map(|f| f.emb.clone()).collect();
    let labels = dbscan(&embs, st.face_distance, st.face_min_photos.max(2));
    let mut groups: HashMap<i64, Vec<i64>> = HashMap::new();
    for (f, l) in leftover.iter().zip(&labels) {
        if *l == NOISE {
            res.ungrouped += 1;
        } else {
            groups.entry(*l).or_default().push(f.id);
        }
    }
    for ids in groups.values() {
        tx.execute("INSERT INTO persons(name) VALUES(NULL)", [])?;
        let pid = tx.last_insert_rowid();
        for id in ids {
            tx.execute("UPDATE faces SET person_id=?2 WHERE id=?1", params![id, pid])?;
        }
        res.new_people += 1;
    }
    refresh_covers(&tx)?;
    tx.commit()?;
    Ok(res)
}

/// Forget automatic grouping (keeps names, confirmed faces and rejections), then re-run.
pub fn regroup(c: &mut Connection, st: &Settings) -> Result<ClusterResult> {
    c.execute("UPDATE faces SET person_id=NULL WHERE confirmed=0 AND model=?1", [&st.face_model])?;
    c.execute("DELETE FROM persons WHERE name IS NULL AND id NOT IN (SELECT person_id FROM faces WHERE person_id IS NOT NULL)", [])?;
    update(c, st)
}

/// Cover = largest, most confident face of each person (unless the user picked one).
pub fn refresh_covers(c: &Connection) -> Result<()> {
    c.execute_batch(
        "UPDATE persons SET cover_face_id = (
            SELECT f.id FROM faces f WHERE f.person_id = persons.id
            ORDER BY f.confirmed DESC, f.score * MIN(f.min_side, 200) DESC LIMIT 1)
         WHERE cover_face_id IS NULL OR cover_face_id NOT IN (SELECT id FROM faces WHERE person_id = persons.id);
         DELETE FROM persons WHERE name IS NULL AND id NOT IN (SELECT person_id FROM faces WHERE person_id IS NOT NULL);",
    )?;
    Ok(())
}

pub fn rename(c: &Connection, person: i64, name: &str) -> Result<()> {
    let name = name.trim();
    c.execute("UPDATE persons SET name=?2 WHERE id=?1", params![person, if name.is_empty() { None } else { Some(name) }])?;
    // Naming a person is a strong confirmation of the group as it stands.
    c.execute("UPDATE faces SET confirmed=1 WHERE person_id=?1", [person])?;
    Ok(())
}

/// Merge `from` people into `into`. If `into` has no name, it inherits the first name found.
pub fn merge(c: &mut Connection, into: i64, from: &[i64]) -> Result<()> {
    let tx = c.transaction()?;
    for &f in from.iter().filter(|&&f| f != into) {
        tx.execute(
            "UPDATE persons SET name = COALESCE(name, (SELECT name FROM persons WHERE id=?2)) WHERE id=?1",
            params![into, f],
        )?;
        tx.execute("UPDATE faces SET person_id=?1, confirmed=1 WHERE person_id=?2", params![into, f])?;
        tx.execute("UPDATE faces SET rejected_person=NULL WHERE rejected_person=?1", [f])?;
        tx.execute("DELETE FROM persons WHERE id=?1", [f])?;
    }
    refresh_covers(&tx)?;
    tx.commit()?;
    Ok(())
}

/// "This isn't them": detach faces and remember not to re-attach them there.
pub fn remove_faces(c: &mut Connection, face_ids: &[i64]) -> Result<()> {
    let tx = c.transaction()?;
    for id in face_ids {
        tx.execute("UPDATE faces SET rejected_person=person_id, person_id=NULL, confirmed=0 WHERE id=?1", [id])?;
    }
    refresh_covers(&tx)?;
    tx.commit()?;
    Ok(())
}

/// Put faces into a person by hand (e.g. from the "ungrouped" list).
pub fn assign_faces(c: &mut Connection, face_ids: &[i64], person: i64) -> Result<()> {
    let tx = c.transaction()?;
    for id in face_ids {
        tx.execute("UPDATE faces SET person_id=?2, confirmed=1, rejected_person=NULL WHERE id=?1", params![id, person])?;
    }
    refresh_covers(&tx)?;
    tx.commit()?;
    Ok(())
}

pub fn set_hidden(c: &Connection, person: i64, hidden: bool) -> Result<()> {
    c.execute("UPDATE persons SET hidden=?2 WHERE id=?1", params![person, hidden])?;
    Ok(())
}
