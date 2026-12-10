//! editor/undo_tree 的性质测试：撤销/重做的高层定律。
//! - 撤销到根恢复初始文本。
//! - 沿最后子分支重做到最深恢复最终文本（throttle 窗外每次新节点）。

use mt_core::selection::Selection;
use mt_core::undo_tree::UndoTree;
use ropey::Rope;
use proptest::prelude::*;

fn text() -> impl Strategy<Value = String> {
    proptest::collection::vec(proptest::sample::select(&['a', 'b', 'c', '你', '好']), 0..60)
        .prop_map(|cs| cs.into_iter().collect())
}

/// 撤到根：连续 go_to_parent 直到 None，返回根快照。
fn undo_to_root(tree: &mut UndoTree) -> (Rope, Selection) {
    while tree.go_to_parent().is_some() {}
    tree.current().map(|n| (n.snapshot.clone(), n.selection.clone()))
        .expect("tree never empty")
}

/// 沿最后子分支重做到最深。
fn redo_to_deepest(tree: &mut UndoTree) -> (Rope, Selection) {
    loop {
        let cur_id = tree.current().expect("current node").id.clone();
        let children = tree.children_of(&cur_id);
        match children.last() {
            Some(child) => {
                let child_id = child.id.clone();
                tree.switch_to(&child_id).expect("switch to child");
            }
            None => break,
        }
    }
    tree.current().map(|n| (n.snapshot.clone(), n.selection.clone()))
        .expect("tree has current")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// 撤销到根恢复初始文本；重做到最深恢复最终文本。
    #[test]
    fn prop_undo_redo_roundtrip(t in text(), n in 0usize..20) {
        let mut tree = UndoTree::init(Rope::from(t.clone()), Selection::single(0), 0, 128);
        let mut final_text = t.clone();
        let mut ts = 1u64;
        for _ in 0..n {
            final_text.push('x');
            tree.append(Rope::from(final_text.clone()), Selection::single(final_text.len()), ts);
            ts += 1001; // 节流窗口(1000ms)外 → 每个 append 都是新节点
        }
        let (root_rope, _) = undo_to_root(&mut tree);
        prop_assert_eq!(root_rope.to_string(), t, "undo all -> initial");
        let (deep_rope, _) = redo_to_deepest(&mut tree);
        prop_assert_eq!(deep_rope.to_string(), final_text, "redo all -> final");
    }
}