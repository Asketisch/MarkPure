---
title: 欢迎使用 MarkPure
edition: pureRust
tags: [welcome, gallery]
---

# 欢迎使用 MarkPure

纯 Rust + GPUI 渲染的本地优先所见即所得 Markdown 编辑器：写作即排版，保存永远是标准 `.md`。本文档就是能力图鉴，逐项展示全部渲染能力：
**粗体**、*斜体*、***粗斜体***、~~删除线~~、==高亮揭示==、`行内代码`、上标 x^2^、下标 H~2~O、行内公式 $e^{i\pi}+1=0$、脚注引用[^1]、[外部链接](https://github.com/Asketisch/MarkPure)、[[维基链接]] 与话题标签 #welcome。

[TOC]

## 列表与任务

- 无序列表
  - 支持任意嵌套
    1. 嵌套有序列表

1. 有序列表自动编号
2. 任务清单项见下

- [x] 已完成任务（复选框可直接点击切换）
- [ ] 未完成任务

## 标题层级

### 三级标题
#### 四级标题
##### 五级标题
###### 六级标题

## 引用与 Callout

> 普通引用块，可以嵌套：
>
> > 更深层的引用。

> [!NOTE]
> 中性提示：文件保存时始终是纯文本 Markdown，无任何私有格式。

> [!TIP]
> 输入 `/` 或 `@` 快速插入块元素，输入 `[[` 补全工作区维基链接，`⌘⇧P` 打开命令面板。

> [!IMPORTANT]
> 全部界面由 GPUI 直接 GPU 绘制，没有 WebView，没有 Node 工具链。

> [!WARNING]
> 外部修改与缓冲区不一致时会弹出冲突提示。

> [!CAUTION]
> 危险操作（清空、覆盖）都有二次确认。

## 表格

| 模块 | 职责 | 状态 |
| :--- | :--- | :---: |
| `mp_typeset` | 块级、行内、公式与矢量图排版 | ✅ |
| `mp_editor` | 多标签、工作区索引与命令中心 | ✅ |
| `mt_core` | 7 套内置主题与三语国际化 | ✅ |

## 代码块

```rust
fn main() {
    let doc = Document::from_content("# Hello MarkPure", None, Encoding::Utf8);
    println!("{} bytes", doc.content().len());
}
```

## 数学公式（纯 Rust TeX 排版）

行内：$E = mc^2$ 与求根公式 $x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}$。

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

## Mermaid 矢量图（纯 Rust 即时渲染）

### 流程图

```mermaid
flowchart LR
  A[输入] --> B{解析}
  B -->|AST| C(排版引擎)
  B -->|失败| D[回退]
  C ==> E((GPU))
  C -.-> F[帧缓存]
```

### 时序图

```mermaid
sequenceDiagram
  participant U as 用户
  participant E as 编辑器
  participant T as 排版引擎
  U->>E: 键入文本
  E->>T: 请求布局
  T-->>E: DisplayList
  E-->>U: 60fps 重绘
  Note over U,T: 端到端纯 Rust
```

### 类图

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

### ER 图

```mermaid
erDiagram
  USER ||--o{ DOCUMENT : owns
  DOCUMENT }o--|| TAG : marks
```

### 甘特图

```mermaid
gantt
  title 版本路线
  内核重写: done, 4d
  排版引擎: 5d
  发布打包: 2d
```

### 饼图

```mermaid
pie
  title 模块占比
  "mp_typeset": 45
  "mp_editor": 35
  "其余 crate": 20
```

### 思维导图

```mermaid
mindmap
  MarkPure
    写作
      WYSIWYG
      Vim 模式
    排版
      TeX 数学
      Mermaid 矢量图
```

### 分支图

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

## 更多能力

- 图片：拖拽即自动存入 `.assets/images/` 并内嵌显示，支持本地与远程图片、`![alt](url){width=320 align=center}` 对齐属性。
- 折叠块 `<details>`、PlantUML、Frontmatter 均可经 `/` 命令插入。
- 编辑能力：多光标与列选择、分支撤销树、Vim 模式、拼写检查、工作区搜索替换、反向链接与书签。
- 主题：设置面板内置 7 套配色与亮暗模式，语言可切 简体中文 / English / 日本語。

[^1]: 脚注会自动编号并汇总在文末，点击上标可跳转。
