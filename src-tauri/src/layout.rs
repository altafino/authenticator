//! Pins and manual ordering (docs/plans/pin-and-reorder.md).
//!
//! This module is the single owner of the ordering rules (eng decision E4):
//! - stale ids (deleted by either app) are skipped and pruned on the next write;
//! - a never-arranged section is A–Z by name;
//! - in an arranged section, ids missing from the saved order follow it in
//!   ascending id, i.e. creation order, because ids are AUTOINCREMENT (E12);
//! - saving a visible order merges it into the full order, so items hidden at
//!   the time (pinned away, all-pinned group) keep their slots (E11).
//!
//! Everything here is pure: it works on ids and names, never on the DB.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

/// Layout for one database file. Stored in settings.json, keyed by DB path.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DbLayout {
    /// Pinned account ids, in display order.
    pub pinned: Vec<i64>,
    /// Provider ids, in display order. Empty = never arranged (A–Z).
    pub group_order: Vec<i64>,
    /// Provider id (as string, JSON keys are strings) -> account ids in display order.
    pub account_order: BTreeMap<String, Vec<i64>>,
    /// Account id (as string) -> name of its custom icon in this app's `account-icons`
    /// folder. This app only: the shared DB has no per-account image.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub icons: BTreeMap<String, String>,
}

impl DbLayout {
    pub fn is_empty(&self) -> bool {
        self.pinned.is_empty() && self.group_order.is_empty() && self.account_order.is_empty() && self.icons.is_empty()
    }

    /// True when there is a manual order to reset (pins don't count, D15).
    pub fn has_custom_order(&self) -> bool {
        !self.group_order.is_empty() || self.account_order.values().any(|v| !v.is_empty())
    }
}

/// What the layout code needs to know about one account.
#[derive(Debug, Clone)]
pub struct Item {
    pub id: i64,
    pub name: String,
    pub provider_id: i64,
    pub provider_name: String,
}

/// Ordered sections, as ids. The command layer maps ids back to full rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sections {
    pub pinned: Vec<i64>,
    /// (provider id, account ids) in display order; groups with no unpinned account are left out.
    pub groups: Vec<(i64, Vec<i64>)>,
}

/// Which list a reorder applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Section {
    Pinned,
    Groups,
    Group { provider_id: i64 },
}

/// Order `present` (id, sort name) by `saved`, per the module rules.
fn order_ids(saved: &[i64], present: &[(i64, String)]) -> Vec<i64> {
    let names: HashMap<i64, &str> = present.iter().map(|(id, n)| (*id, n.as_str())).collect();
    if saved.is_empty() {
        let mut v: Vec<(i64, String)> = present.iter().map(|(id, n)| (*id, n.to_lowercase())).collect();
        v.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
        return v.into_iter().map(|(id, _)| id).collect();
    }
    let mut seen = HashSet::new();
    let mut out: Vec<i64> = saved
        .iter()
        .copied()
        .filter(|id| names.contains_key(id) && seen.insert(*id))
        .collect();
    let mut unseen: Vec<i64> = present.iter().map(|(id, _)| *id).filter(|id| !seen.contains(id)).collect();
    unseen.sort_unstable();
    unseen.dedup();
    out.extend(unseen);
    out
}

fn provider_names(items: &[Item]) -> Vec<(i64, String)> {
    let mut seen = HashSet::new();
    items
        .iter()
        .filter(|i| seen.insert(i.provider_id))
        .map(|i| (i.provider_id, i.provider_name.clone()))
        .collect()
}

fn accounts_of(items: &[Item], provider_id: i64) -> Vec<(i64, String)> {
    items
        .iter()
        .filter(|i| i.provider_id == provider_id)
        .map(|i| (i.id, i.name.clone()))
        .collect()
}

/// Full order of every provider that has accounts (including all-pinned ones).
fn full_group_order(layout: &DbLayout, items: &[Item]) -> Vec<i64> {
    order_ids(&layout.group_order, &provider_names(items))
}

/// Full order of one provider's accounts (including pinned ones).
fn full_account_order(layout: &DbLayout, items: &[Item], provider_id: i64) -> Vec<i64> {
    let saved = layout
        .account_order
        .get(&provider_id.to_string())
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    order_ids(saved, &accounts_of(items, provider_id))
}

pub fn build_sections(layout: &DbLayout, items: &[Item]) -> Sections {
    let ids: HashSet<i64> = items.iter().map(|i| i.id).collect();
    let mut seen = HashSet::new();
    let pinned: Vec<i64> = layout
        .pinned
        .iter()
        .copied()
        .filter(|id| ids.contains(id) && seen.insert(*id))
        .collect();
    let pinned_set: HashSet<i64> = pinned.iter().copied().collect();
    let groups = full_group_order(layout, items)
        .into_iter()
        .filter_map(|pid| {
            let accounts: Vec<i64> = full_account_order(layout, items, pid)
                .into_iter()
                .filter(|id| !pinned_set.contains(id))
                .collect();
            (!accounts.is_empty()).then_some((pid, accounts))
        })
        .collect();
    Sections { pinned, groups }
}

/// Put `visible` (the new order of the items that were on screen) into the
/// slots those items occupy in `full`; everything else keeps its slot.
fn merge(full: &[i64], visible: &[i64]) -> Vec<i64> {
    let in_full: HashSet<i64> = full.iter().copied().collect();
    let mut seen = HashSet::new();
    let visible: Vec<i64> = visible
        .iter()
        .copied()
        .filter(|id| in_full.contains(id) && seen.insert(*id))
        .collect();
    let vis_set: HashSet<i64> = visible.iter().copied().collect();
    let mut next = visible.into_iter();
    full.iter()
        .map(|id| if vis_set.contains(id) { next.next().unwrap_or(*id) } else { *id })
        .collect()
}

/// Remove ids that no longer exist from the stored layout.
pub fn prune(layout: &mut DbLayout, items: &[Item]) {
    let ids: HashSet<i64> = items.iter().map(|i| i.id).collect();
    let providers: HashSet<i64> = items.iter().map(|i| i.provider_id).collect();
    let mut seen = HashSet::new();
    layout.pinned.retain(|id| ids.contains(id) && seen.insert(*id));
    layout.group_order.retain(|id| providers.contains(id));
    layout.account_order.retain(|pid, list| {
        let keep = pid.parse::<i64>().is_ok_and(|p| providers.contains(&p));
        list.retain(|id| items.iter().any(|i| i.id == *id && pid.parse() == Ok(i.provider_id)));
        keep && !list.is_empty()
    });
    layout.icons.retain(|id, _| id.parse::<i64>().is_ok_and(|id| ids.contains(&id)));
}

/// Set (`Some(name)`) or clear an account's custom icon. Returns the name it replaced.
pub fn set_icon(layout: &mut DbLayout, items: &[Item], id: i64, icon: Option<String>) -> Result<Option<String>, String> {
    if !items.iter().any(|i| i.id == id) {
        return Err("This account no longer exists. Reload the list.".into());
    }
    let old = match icon {
        Some(name) => layout.icons.insert(id.to_string(), name),
        None => layout.icons.remove(&id.to_string()),
    };
    prune(layout, items);
    Ok(old)
}

/// Pin (appended at the end of Pinned) or unpin an account.
pub fn set_pinned(layout: &mut DbLayout, items: &[Item], id: i64, pinned: bool) -> Result<(), String> {
    if !items.iter().any(|i| i.id == id) {
        return Err("This account no longer exists. Reload the list.".into());
    }
    layout.pinned.retain(|x| *x != id);
    if pinned {
        layout.pinned.push(id);
    }
    prune(layout, items);
    Ok(())
}

/// Save a new visible order for one section (merged, E11).
pub fn set_order(layout: &mut DbLayout, items: &[Item], section: Section, visible: &[i64]) -> Result<(), String> {
    match section {
        Section::Pinned => {
            let current = build_sections(layout, items).pinned;
            layout.pinned = merge(&current, visible);
        }
        Section::Groups => {
            let full = full_group_order(layout, items);
            layout.group_order = merge(&full, visible);
        }
        Section::Group { provider_id } => {
            if !items.iter().any(|i| i.provider_id == provider_id) {
                return Err("This provider no longer has accounts. Reload the list.".into());
            }
            let full = full_account_order(layout, items, provider_id);
            layout.account_order.insert(provider_id.to_string(), merge(&full, visible));
        }
    }
    prune(layout, items);
    Ok(())
}

/// Back to A–Z everywhere; pins are kept (D15).
pub fn reset_order(layout: &mut DbLayout, items: &[Item]) {
    layout.group_order.clear();
    layout.account_order.clear();
    prune(layout, items);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: i64, name: &str, pid: i64, pname: &str) -> Item {
        Item { id, name: name.into(), provider_id: pid, provider_name: pname.into() }
    }

    /// Google(1): a=1, b=2, c=3; Hetzner(2): srv=4; Microsoft(3): x=5
    fn items() -> Vec<Item> {
        vec![
            item(1, "a", 1, "Google"),
            item(2, "b", 1, "Google"),
            item(3, "c", 1, "Google"),
            item(4, "srv", 2, "Hetzner"),
            item(5, "x", 3, "Microsoft"),
        ]
    }

    #[test]
    fn default_is_alphabetical_and_case_insensitive() {
        let its = vec![item(1, "b", 2, "zeta"), item(2, "A", 1, "Alpha"), item(3, "a2", 1, "Alpha")];
        let s = build_sections(&DbLayout::default(), &its);
        assert_eq!(s.pinned, Vec::<i64>::new());
        assert_eq!(s.groups, vec![(1, vec![2, 3]), (2, vec![1])]);
    }

    #[test]
    fn pinned_moves_out_and_all_pinned_group_is_hidden() {
        let mut l = DbLayout::default();
        set_pinned(&mut l, &items(), 4, true).unwrap();
        set_pinned(&mut l, &items(), 2, true).unwrap();
        let s = build_sections(&l, &items());
        assert_eq!(s.pinned, vec![4, 2]);
        assert_eq!(s.groups, vec![(1, vec![1, 3]), (3, vec![5])]);
        set_pinned(&mut l, &items(), 4, false).unwrap();
        assert_eq!(build_sections(&l, &items()).pinned, vec![2]);
    }

    #[test]
    fn stale_ids_are_skipped_and_pruned() {
        let mut l = DbLayout {
            pinned: vec![99, 1],
            group_order: vec![77, 3, 1],
            account_order: BTreeMap::from([("1".into(), vec![88, 3, 1]), ("42".into(), vec![9])]),
            ..Default::default()
        };
        let s = build_sections(&l, &items());
        assert_eq!(s.pinned, vec![1]);
        assert_eq!(s.groups, vec![(3, vec![5]), (1, vec![3, 2]), (2, vec![4])]);
        prune(&mut l, &items());
        assert_eq!(l.pinned, vec![1]);
        assert_eq!(l.group_order, vec![3, 1]);
        assert_eq!(l.account_order, BTreeMap::from([("1".into(), vec![3, 1])]));
    }

    #[test]
    fn new_ids_in_arranged_section_follow_in_creation_order() {
        // E12: arrange Google, then add "zulu" (id 6) and "alpha" (id 7).
        let mut l = DbLayout::default();
        set_order(&mut l, &items(), Section::Group { provider_id: 1 }, &[3, 1, 2]).unwrap();
        let mut its = items();
        its.push(item(6, "zulu", 1, "Google"));
        its.push(item(7, "alpha", 1, "Google"));
        assert_eq!(build_sections(&l, &its).groups[0], (1, vec![3, 1, 2, 6, 7]));
        // A never-arranged group stays A–Z with new accounts.
        its.push(item(8, "aaa", 2, "Hetzner"));
        assert_eq!(build_sections(&l, &its).groups[1], (2, vec![8, 4]));
        // New provider goes after an arranged group list.
        set_order(&mut l, &its, Section::Groups, &[3, 2, 1]).unwrap();
        its.push(item(9, "new", 10, "AAA first alphabetically"));
        let order: Vec<i64> = build_sections(&l, &its).groups.iter().map(|g| g.0).collect();
        assert_eq!(order, vec![3, 2, 1, 10]);
    }

    #[test]
    fn pin_reorder_unpin_restores_slot() {
        // E11: Google arranged a, b, c; pin b; swap a and c; unpin b -> c, b, a.
        let mut l = DbLayout::default();
        set_order(&mut l, &items(), Section::Group { provider_id: 1 }, &[1, 2, 3]).unwrap();
        set_pinned(&mut l, &items(), 2, true).unwrap();
        assert_eq!(build_sections(&l, &items()).groups[0], (1, vec![1, 3]));
        set_order(&mut l, &items(), Section::Group { provider_id: 1 }, &[3, 1]).unwrap();
        set_pinned(&mut l, &items(), 2, false).unwrap();
        assert_eq!(build_sections(&l, &items()).groups[0], (1, vec![3, 2, 1]));
    }

    #[test]
    fn hidden_all_pinned_group_keeps_slot_during_group_reorder() {
        // Groups A–Z: Google(1), Hetzner(2), Microsoft(3). Pin Hetzner's only account,
        // reorder the visible groups to Microsoft, Google, then unpin.
        let mut l = DbLayout::default();
        set_pinned(&mut l, &items(), 4, true).unwrap();
        set_order(&mut l, &items(), Section::Groups, &[3, 1]).unwrap();
        set_pinned(&mut l, &items(), 4, false).unwrap();
        let order: Vec<i64> = build_sections(&l, &items()).groups.iter().map(|g| g.0).collect();
        assert_eq!(order, vec![3, 2, 1]);
    }

    #[test]
    fn pinned_reorder_and_partial_or_bogus_requests() {
        let mut l = DbLayout::default();
        for id in [1, 4, 5] {
            set_pinned(&mut l, &items(), id, true).unwrap();
        }
        set_order(&mut l, &items(), Section::Pinned, &[5, 1, 4]).unwrap();
        assert_eq!(build_sections(&l, &items()).pinned, vec![5, 1, 4]);
        // Unknown ids are ignored; ids left out keep their slots.
        set_order(&mut l, &items(), Section::Pinned, &[4, 999, 5]).unwrap();
        assert_eq!(build_sections(&l, &items()).pinned, vec![4, 1, 5]);
        assert!(set_pinned(&mut l, &items(), 999, true).is_err());
        assert!(set_order(&mut l, &items(), Section::Group { provider_id: 999 }, &[1]).is_err());
    }

    #[test]
    fn reset_keeps_pins() {
        let mut l = DbLayout::default();
        set_pinned(&mut l, &items(), 5, true).unwrap();
        set_order(&mut l, &items(), Section::Groups, &[2, 1]).unwrap();
        set_order(&mut l, &items(), Section::Group { provider_id: 1 }, &[3, 2, 1]).unwrap();
        assert!(l.has_custom_order());
        reset_order(&mut l, &items());
        assert!(!l.has_custom_order());
        let s = build_sections(&l, &items());
        assert_eq!(s.pinned, vec![5]);
        assert_eq!(s.groups, vec![(1, vec![1, 2, 3]), (2, vec![4])]);
    }

    #[test]
    fn section_json_shape() {
        let s: Section = serde_json::from_str(r#"{"kind":"group","provider_id":7}"#).unwrap();
        assert_eq!(s, Section::Group { provider_id: 7 });
        let s: Section = serde_json::from_str(r#"{"kind":"pinned"}"#).unwrap();
        assert_eq!(s, Section::Pinned);
    }

    #[test]
    fn icons_survive_reorder_and_reset_and_are_pruned_with_their_account() {
        let items = vec![item(1, "a", 10, "P"), item(2, "b", 10, "P")];
        let mut l = DbLayout::default();
        assert_eq!(set_icon(&mut l, &items, 1, Some("1-100".into())), Ok(None));
        assert_eq!(set_icon(&mut l, &items, 1, Some("1-200".into())), Ok(Some("1-100".into())));
        assert!(!l.is_empty() && !l.has_custom_order());
        set_order(&mut l, &items, Section::Group { provider_id: 10 }, &[2, 1]).unwrap();
        reset_order(&mut l, &items);
        assert_eq!(l.icons.get("1").map(String::as_str), Some("1-200"));
        // Account 1 deleted (by either app): its icon entry goes on the next write.
        prune(&mut l, &items[1..]);
        assert!(l.icons.is_empty());
        assert!(set_icon(&mut l, &items, 99, Some("x".into())).is_err());
        assert_eq!(set_icon(&mut l, &items, 2, None), Ok(None));
    }
}
