use super::*;

fn rope(s: &str) -> Rope {
    Rope::from_str(s)
}

#[test]
fn init_and_empty_invariants() {
    let empty = UndoTree::empty(7);
    assert_eq!(empty.count(), 0);
    assert_eq!(empty.max_nodes, 7);

    let tree = UndoTree::init(rope("hello"), Selection::single(5), 100, MAX_NODES_DEFAULT);
    assert_eq!(tree.root_id, "b0");
    assert_eq!(tree.current_id, "b0");
    assert_eq!(tree.next_id, 1);
    let root = tree.node("b0").unwrap();
    assert!(root.is_current);
    assert_eq!(root.display_label(), "hello");
}

#[test]
fn append_forms_chain_and_throttle_behavior() {
    let mut tree = UndoTree::init(rope("a"), Selection::single(1), 0, MAX_NODES_DEFAULT);
    let b1 = tree.append(rope("ab"), Selection::single(2), 1000);
    let b2 = tree.append(rope("abc"), Selection::single(3), 5000);
    assert_eq!(tree.children_of("b0").len(), 1);
    assert_eq!(tree.children_of(&b1)[0].id, b2);
    assert_eq!(tree.current_id, b2);

    // 切回 b1 后在节流窗口内追加，直接原地更新叶子 b2
    tree.switch_to(&b1);
    let t_b2 = tree.node(&b2).unwrap().timestamp_ms;
    let updated = tree.append(rope("ab2"), Selection::single(3), t_b2 + 500);
    assert_eq!(updated, b2);
    assert_eq!(tree.node(&b2).unwrap().snapshot.to_string(), "ab2");

    // 超过节流窗口创建新分支 b3
    let b3 = tree.append(rope("ab3"), Selection::single(3), t_b2 + THROTTLE_MS + 100);
    assert_ne!(b3, b2);
}

#[test]
fn switch_forks_sibling_and_truncates_ancestors() {
    let mut tree = UndoTree::init(rope("a"), Selection::single(0), 0, MAX_NODES_DEFAULT);
    let b1 = tree.append(rope("b"), Selection::single(1), 2000);
    let b2 = tree.append(rope("c"), Selection::single(1), 4000);

    let (snap, _) = tree.switch_to(&b1).unwrap();
    assert_eq!(snap.to_string(), "b");
    assert!(!tree.node(&b2).unwrap().is_current);
    assert!(tree.node(&b1).unwrap().is_current);

    let b3 = tree.append(rope("c-branch"), Selection::single(1), 6000);
    assert_ne!(b3, b2);
    assert_eq!(tree.children_of(&b1).len(), 2);
    assert!(tree.is_forked());
    assert_eq!(tree.find_lca(&b2, &b3).as_deref(), Some(b1.as_str()));

    assert!(tree.switch_to("b0").is_some());
    assert!(!tree.node(&b1).unwrap().is_current);
    assert!(tree.switch_to("b0").is_none());
    assert!(tree.switch_to("b999").is_none());
}

#[test]
fn prune_protects_root_current_and_ancestors() {
    let mut tree = UndoTree::init(rope("a"), Selection::single(0), 0, MAX_NODES_DEFAULT);
    let b1 = tree.append(rope("b"), Selection::single(1), 2000);
    let b2 = tree.append(rope("c"), Selection::single(1), 4000);
    tree.switch_to(&b1);
    let b3 = tree.append(rope("c2"), Selection::single(1), 6000);

    assert!(!tree.prune("b0"));
    assert!(!tree.prune(&b1));
    assert!(!tree.prune(&b3));
    assert!(!tree.prune("b999"));
    assert!(tree.prune(&b2));
    assert!(tree.node(&b2).is_none());
    assert_eq!(tree.current_id, b3);
}

#[test]
fn label_collapse_and_gc_lru() {
    let mut tree = UndoTree::init(rope("a"), Selection::single(0), 0, 100);
    let b1 = tree.append(rope("a1"), Selection::single(2), 1000);
    let _b2 = tree.append(rope("a2"), Selection::single(2), 3000);
    let b3 = tree.append(rope("a3"), Selection::single(2), 5000);
    tree.switch_to(&b1);
    let _b4 = tree.append(rope("fork"), Selection::single(4), 7000);
    assert_eq!(tree.count(), 5);

    assert!(tree.set_label("b0", "Initial"));
    assert_eq!(tree.node("b0").unwrap().display_label(), "Initial");
    assert!(tree.set_collapsed("b0", true));
    assert!(tree.node("b0").unwrap().collapsed);

    tree.max_nodes = 4;
    tree.gc_lru();
    assert_eq!(tree.count(), 4);
    assert!(tree.node(&b3).is_none());
}

#[test]
fn preview_and_traversal_helpers() {
    let long = "x".repeat(60);
    let preview = node_text_preview(&rope(&long), 32);
    assert_eq!(preview.chars().count(), 33);
    assert!(preview.ends_with('…'));
    assert_eq!(node_text_preview(&rope("   \n  "), 32), "(empty)");

    let mut tree = UndoTree::init(rope("a"), Selection::single(0), 0, MAX_NODES_DEFAULT);
    let b1 = tree.append(rope("b"), Selection::single(1), 2000);
    let b2 = tree.append(rope("c"), Selection::single(1), 4000);
    assert_eq!(tree.path_to(&b2), vec!["b0".to_string(), b1.clone(), b2.clone()]);
    assert_eq!(tree.walk_to_root(&b2), vec![b2, b1, "b0".to_string()]);
}
