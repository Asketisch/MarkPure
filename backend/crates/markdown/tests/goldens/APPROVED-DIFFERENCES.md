# 有意变更清单（差分层）

旧实现（`f5ebf3f`）与当前纯 Rust 重写之间**有意**的行为差异。
每行是 golden key 的前缀匹配（`*` 结尾）；在名单上的差异不会被 `tests/goldens.rs` 判为回归。

新增差异前先确认三件事：
1. 这是**有意**的行为变更（不是 bug / 漂移）。
2. 变更已有一个单元/属性/E2E 测试锁定。
3. 写清旧行为 → 新行为 → 为什么变。

（当前为空 —— 无有意差异。若有，加在这里。）

# 语法

- `synthetic.md:export_html` —— 该语料的 HTML 导出有意不同（example）
- `docs/FEATURES.md:headings*` —— 所有 heading 输出有意不同