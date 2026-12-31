//! Tab groups: tabs that stay side by side under one name and colour. The tabs of a group are always next to each other, and pinned tabs are never in one.
use super::{new_id, settings::or_default};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub const COLOURS: &[&str] = &["grey", "blue", "red", "yellow", "green", "pink", "purple", "cyan", "orange"];

/// A group as it's saved, with each of its tabs, so that wherever a tab goes its group can be made again.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedGroup { #[serde(deserialize_with = "or_default")] pub id: String, #[serde(deserialize_with = "or_default")] pub name: String, #[serde(deserialize_with = "or_default")] pub colour: String, pub folded: bool }

pub struct Group { pub id: String, pub name: RefCell<String>, pub colour: Cell<&'static str>, /** Only its name shows, not its tabs. */ pub folded: Cell<bool> }
impl Group {
    pub fn new(colour: &'static str) -> Rc<Self> { Rc::new(Self { id: new_id(), name: Default::default(), colour: Cell::new(colour), folded: Cell::new(false) }) }
    pub fn from(s: &SavedGroup) -> Rc<Self> { Rc::new(Self { id: if s.id.is_empty() || !s.id.bytes().all(|b| b.is_ascii_alphanumeric()) { new_id() } else { s.id.clone() }, name: RefCell::new(s.name.chars().take(60).collect()), colour: Cell::new(COLOURS.iter().find(|c| **c == s.colour).unwrap_or(&COLOURS[0])), folded: Cell::new(s.folded) }) }
    pub fn save(&self) -> SavedGroup { SavedGroup { id: self.id.clone(), name: self.name.borrow().clone(), colour: self.colour.get().into(), folded: self.folded.get() } }
}

/// What matters about a tab for where others can go: whether it's pinned, and its group.
pub type Slot<'a> = (bool, Option<&'a str>);
/// First and one past the last tab of a group.
pub fn span(l: &[Slot], id: &str) -> Option<(usize, usize)> { let a = l.iter().position(|s| s.1 == Some(id))?; Some((a, l.iter().rposition(|s| s.1 == Some(id))? + 1)) }
/// The nearest allowed place to `at` for a tab that is about to be added.
pub fn spot(l: &[Slot], (pinned, group): Slot, at: usize) -> usize {
    let pins = l.iter().filter(|s| s.0).count(); if pinned { return at.min(pins) } let at = at.clamp(pins, l.len());
    if let Some((a, b)) = group.and_then(|g| span(l, g)) { return at.clamp(a, b) }
    // never in the middle of a group it isn't in
    if at > 0 && at < l.len() && let (Some(a), Some(b)) = (l[at - 1].1, l[at].1) && a == b { return span(l, a).map_or(at, |s| s.1) } at
}
/// The group a tab belongs to after being dragged to place `i`: the one it's now in the middle of, or its own if it's still beside it.
pub fn joins<'a>(l: &[Slot<'a>], i: usize) -> Option<&'a str> {
    let left = if i > 0 { l[i - 1].1 } else { None }; let right = l.get(i + 1).and_then(|s| s.1); if left.is_some() && left == right { return left } let own = l[i].1?;
    let alone = !l.iter().enumerate().any(|(n, s)| n != i && s.1 == Some(own)); (alone || left == Some(own) || right == Some(own)).then_some(own)
}

#[cfg(test)]
mod tests {
    use super::*;
    const L: &[Slot] = &[(true, None), (false, None), (false, Some("a")), (false, Some("a")), (false, Some("b")), (false, None)];
    #[test] fn a_tab_goes_where_its_group_is() { assert_eq!(spot(L, (false, Some("a")), 99), 4); assert_eq!(spot(L, (false, Some("a")), 0), 2); assert_eq!(spot(L, (false, Some("a")), 3), 3); assert_eq!(spot(L, (false, Some("new")), 3), 4) }
    #[test] fn others_stay_out_of_it() { assert_eq!(spot(L, (false, None), 3), 4); assert_eq!(spot(L, (false, None), 4), 4); assert_eq!(spot(L, (false, None), 2), 2); assert_eq!(spot(L, (false, None), 0), 1); assert_eq!(spot(L, (true, None), 5), 1); assert_eq!(spot(&[], (false, None), 7), 0) }
    #[test] fn dragging_in_and_out() {
        assert_eq!(joins(&[(false, Some("a")), (false, None), (false, Some("a"))], 1), Some("a")); assert_eq!(joins(&[(false, Some("a")), (false, None), (false, Some("b"))], 1), None);
        assert_eq!(joins(&[(false, Some("a")), (false, None), (false, Some("a"))], 2), None, "left behind"); assert_eq!(joins(&[(false, None), (false, Some("a")), (false, Some("a"))], 1), Some("a")); assert_eq!(joins(&[(false, None), (false, Some("a")), (false, None)], 1), Some("a"), "alone, it takes its group along");
    }
    #[test] fn saved_groups_from_a_damaged_file_are_put_right() { let g = Group::from(&SavedGroup { id: "a b".into(), name: "x".repeat(500), colour: "nonsense".into(), folded: true }); assert!(g.id.len() == 32 && g.name.borrow().len() == 60 && g.colour.get() == "grey" && g.folded.get()); let s: SavedGroup = serde_json::from_str(r#"{"id":null,"name":null}"#).unwrap(); assert_eq!(s, SavedGroup::default()) }
}
