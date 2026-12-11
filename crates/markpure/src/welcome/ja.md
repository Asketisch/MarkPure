---
title: MarkPure へようこそ
edition: pureRust
tags: [welcome, gallery]
---

# MarkPure へようこそ

純 Rust + GPUI 描画のローカルファースト WYSIWYG Markdown エディタ。入力しながらそのまま組版され、保存されるのは常に標準 `.md` です。このドキュメント自体が機能ギャラリーで、すべての描画能力を実演しています：
**太字**、*斜体*、***太字斜体***、~~取り消し線~~、==ハイライト==、`インラインコード`、上付き x^2^、下付き H~2~O、インライン数式 $e^{i\pi}+1=0$、脚注参照[^1]、[外部リンク](https://github.com/Asketisch/MarkPure)、[[Wiki リンク]] とタグ #welcome。

[TOC]

## リストとタスク

- 番号なしリスト
  - 任意の深さまでネスト
    1. 番号付きリストのネスト

1. 番号は自動採番
2. タスクリストは以下の通り

- [x] 完了タスク（クリックで切り替え）
- [ ] 未完了タスク

## 見出しレベル

### レベル 3
#### レベル 4
##### レベル 5
###### レベル 6

## 引用とコールアウト

> 通常の引用（ネスト可）：
>
> > 一段深い引用。

> [!NOTE]
> 保存形式は常にプレーンな Markdown で、独自フォーマットはありません。

> [!TIP]
> `/` や `@` でクイック挿入、`[[` で Wiki リンク補完、`⌘⇧P` でコマンドパレット。

> [!IMPORTANT]
> UI 全体を GPUI が直接 GPU 描画。WebView も Node も不要です。

> [!WARNING]
> 外部変更とバッファが食い違うと競合ダイアログを表示します。

> [!CAUTION]
> 破壊的操作はすべて確認ダイアログを伴います。

## 表

| クレート | 役割 | 状態 |
| :--- | :--- | :---: |
| `mp_typeset` | ブロック・行内・数式・図の組版 | ✅ |
| `mp_editor` | マルチタブ・ワークスペース・コマンド | ✅ |
| `mt_core` | 7 テーマと多言語対応 | ✅ |

## コードブロック

```rust
fn main() {
    let doc = Document::from_content("# Hello MarkPure", None, Encoding::Utf8);
    println!("{} bytes", doc.content().len());
}
```

## 数式（純 Rust の TeX 組版）

インライン：$E = mc^2$ および解の公式 $x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}$。

$$
\lim_{n \to \infty} \left(1 + \frac{1}{n}\right)^n = e
\qquad
\sum_{i=1}^{n} i = \frac{n(n+1)}{2}
\qquad
\int_0^{\infty} e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}
$$

$$
A = \begin{pmatrix} a & b \\ c & d \end{pmatrix}
\qquad
\binom{n}{k} = \frac{n!}{k!\,(n-k)!}
\qquad
f(x) = \begin{cases} 1, & x \ge 0 \\ 0, & \text{else} \end{cases}
$$

$$
\hat{f} \quad \vec{v} \quad \overline{A} \quad \dot{x} \quad \mathbb{R}^n \quad \mathcal{L} \quad \alpha\beta\gamma\delta \quad \forall \epsilon > 0 \quad \exists \delta \le \epsilon
$$

## Mermaid（純 Rust べクターリアルタイム描画）

### フローチャート

```mermaid
flowchart LR
  A[入力] --> B{解析}
  B -->|AST| C(組版)
  B -->|失敗| D[フォールバック]
  C ==> E((GPU))
  C -.-> F[フレームキャッシュ]
```

### シーケンス図

```mermaid
sequenceDiagram
  participant U as ユーザー
  participant E as エディタ
  participant T as 組版エンジン
  U->>E: キー入力
  E->>T: レイアウト依頼
  T-->>E: DisplayList
  E-->>U: 60fps 再描画
  Note over U,T: 全工程純 Rust
```

### クラス図

```mermaid
classDiagram
  class Document {
    +Rope text
    +save()
  }
  class TabSession {
    +Selection sel
    +undo()
  }
  Document --> TabSession
```

### ER 図

```mermaid
erDiagram
  USER ||--o{ DOCUMENT : owns
  DOCUMENT }o--|| TAG : marks
```

### ガントチャート

```mermaid
gantt
  title リリース計画
  カーネル書き換え: done, 4d
  組版エンジン: 5d
  パッケージング: 2d
```

### 円グラフ

```mermaid
pie
  title クレート比率
  "mp_typeset": 45
  "mp_editor": 35
  "その他": 20
```

### マインドマップ

```mermaid
mindmap
  MarkPure
    執筆
      WYSIWYG
      Vim モード
    組版
      TeX 数式
      Mermaid ベクター
```

### ブランチ図

```mermaid
gitGraph
  commit
  branch develop
  commit
  commit id: "typeset"
  checkout main
  merge develop
```

---

## その他の機能

- 画像：ドロップすると `.assets/images/` に保存されインライン表示。ローカル／リモート URL や `![alt](url){width=320 align=center}` 属性に対応。
- `<details>` 折りたたみ、PlantUML、Frontmatter も `/` から挿入可能。
- 編集：マルチカーソル・矩形選択、分岐アンドゥツリー、Vim モード、スペルチェック、ワークスペース検索・置換、バックリンク、ブックマーク。
- 見た目：内蔵 7 テーマと明暗モード、UI 言語切替。

[^1]: 脚注は文末に自動採番され、上付きをクリックすると移動します。
