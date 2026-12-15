//! World-space index for CPU card painting and pointer hit tests.
use crate::graph::Node;
use eframe::egui::{Pos2, Rect};
use std::collections::{HashMap, HashSet};
const CELL: f32 = 512.;
const MAX_CELLS: i64 = 256;
type Cell = (i32, i32);
fn cells(r: Rect) -> Option<Vec<Cell>> {
    if ![r.min.x, r.min.y, r.max.x, r.max.y]
        .iter()
        .all(|x| x.is_finite())
        || r.min.x > r.max.x
        || r.min.y > r.max.y
    {
        return None;
    }
    let a = (
        (r.min.x / CELL).floor() as i32,
        (r.min.y / CELL).floor() as i32,
    );
    let b = (
        (r.max.x / CELL).floor() as i32,
        (r.max.y / CELL).floor() as i32,
    );
    let w = i64::from(b.0) - i64::from(a.0) + 1;
    let h = i64::from(b.1) - i64::from(a.1) + 1;
    if w.saturating_mul(h) > MAX_CELLS {
        return None;
    }
    let mut v = Vec::with_capacity((w * h) as usize);
    for x in a.0..=b.0 {
        for y in a.1..=b.1 {
            v.push((x, y));
        }
    }
    Some(v)
}
#[derive(Default)]
pub struct Index {
    bins: HashMap<Cell, Vec<usize>>,
    large: HashSet<usize>,
    membership: Vec<Option<Vec<Cell>>>,
    ids: HashMap<String, usize>,
}
impl Index {
    pub fn rebuild(&mut self, nodes: &[Node]) {
        self.bins.clear();
        self.large.clear();
        self.membership.clear();
        self.ids.clear();
        for (i, n) in nodes.iter().enumerate() {
            self.ids.insert(n.id.clone(), i);
            let keys = cells(n.rect);
            self.insert(i, &keys);
            self.membership.push(keys);
        }
    }
    fn insert(&mut self, i: usize, keys: &Option<Vec<Cell>>) {
        if let Some(keys) = keys {
            for k in keys {
                self.bins.entry(*k).or_default().push(i);
            }
        } else {
            self.large.insert(i);
        }
    }
    pub fn update_moved(&mut self, nodes: &[Node], moved: &[(String, Pos2)]) {
        for (id, _) in moved {
            let Some(&i) = self.ids.get(id) else { continue };
            let Some(n) = nodes.get(i) else { continue };
            let keys = cells(n.rect);
            if self.membership.get(i) == Some(&keys) {
                continue;
            }
            if let Some(old) = self.membership[i].take() {
                for k in old {
                    let remove = if let Some(v) = self.bins.get_mut(&k) {
                        v.retain(|&v| v != i);
                        v.is_empty()
                    } else {
                        false
                    };
                    if remove {
                        self.bins.remove(&k);
                    }
                }
            } else {
                self.large.remove(&i);
            }
            self.insert(i, &keys);
            self.membership[i] = keys;
        }
    }
    pub fn candidates(&self, r: Rect) -> Vec<usize> {
        let Some(keys) = cells(r) else {
            return (0..self.membership.len()).collect();
        };
        let mut hits: Vec<_> = self.large.iter().copied().collect();
        for k in keys {
            if let Some(v) = self.bins.get(&k) {
                hits.extend(v.iter().copied());
            }
        }
        hits.sort_unstable();
        hits.dedup();
        hits
    }
}
#[cfg(test)]
mod tests {
    use super::{cells, Index};
    use eframe::egui::{pos2, Rect};
    #[test]
    fn negative_coordinates_and_large_queries() {
        let v = cells(Rect::from_min_max(pos2(-513., -1.), pos2(-1., 0.))).unwrap();
        assert!(v.contains(&(-2, -1)));
        assert!(v.contains(&(-1, 0)));
        assert!(cells(Rect::from_min_max(
            pos2(-100000., -100000.),
            pos2(100000., 100000.)
        ))
        .is_none());
        assert!(Index::default()
            .candidates(Rect::from_min_max(
                pos2(-100000., -100000.),
                pos2(100000., 100000.)
            ))
            .is_empty());
    }
}
