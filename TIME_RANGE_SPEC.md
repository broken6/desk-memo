# Desk Memo 新增功能规范：备忘项时间范围与统一时间提醒

> 本文档由需求访谈（`/grill-me`）生成，作为编码 Agent 实现“时间范围”功能及后续验收的唯一依据。

---

## 1. 需求共识

1. **时间范围粒度**：支持精确到 **日期 + 时间（年/月/日 时:分）**，例如 `12-02 09:00 ~ 12-03 18:00`；同一天可简写为 `12-02 09:00 ~ 18:00`。
2. **与现有提醒整合**：将原有的 `⏱ 设置提醒` 升级为统一的时间设置面板：
   - 可设置 **开始时间（`startAt`）** 与 **结束时间（`endAt`）**；
   - 可选勾选 **“开始时提醒”**、**“结束前 15 分钟提醒”**（触发 Windows 原生通知）；
   - **向后兼容**：旧版 `data.json` 中已有的 `reminderAt` 字段不能丢失或报错，需兼容读取/迁移或继续触发。
3. **填写约束与排序**：
   - 允许只填开始时间、只填结束时间、或两者都填（非必填）；
   - 两者都填时需校验 **结束时间 ≥ 开始时间**，若早于开始时间则在面板内给出清晰提示并阻止无效保存；
   - **排序不变**：仍保持“未完成在前、已完成沉底；同组内星标置顶 > 手动拖拽顺序”，不打乱用户手排顺序。
4. **视觉呈现与状态**：
   - 在任务文字下方显示一行紧凑小字时间范围（仅在设置了开始或结束时间且任务未完成时突出展示，已完成任务随文字弱化）；
   - 用柔和颜色状态区分：**未开始**（中性灰）、**进行中**（柔和蓝/绿，即 `startAt <= now <= endAt`）、**已过期**（柔和红，即 `endAt < now` 且未完成）。

---

## 2. 数据结构设计（前后端需严格一致）

### 2.1 Rust (`src-tauri/src/models.rs`) & TypeScript (`src/types/todo.ts`)

在 `Todo` 结构体/接口中新增以下可选字段（务必加上 `#[serde(default)]` 确保旧 `data.json` 反序列化零报错）：

```rust
// models.rs (camelCase)
#[serde(default)]
pub start_at: Option<i64>,
#[serde(default)]
pub end_at: Option<i64>,
#[serde(default)]
pub notify_on_start: bool,
#[serde(default)]
pub notify_before_end: bool,
// 保留原有的 reminder_at: Option<i64> 以兼容旧数据
```

对应 TypeScript (`src/types/todo.ts`)：
```ts
export interface Todo {
  // ...现有字段
  reminderAt: number | null; // 保留兼容旧数据
  startAt?: number | null;
  endAt?: number | null;
  notifyOnStart?: boolean;
  notifyBeforeEnd?: boolean;
}
```

---

## 3. 前后端具体改造要求

### 3.1 前端 UI 与交互（`src/components/TodoItem.tsx`、`src/styles.css` 等）
1. **统一时间设置弹层**：
   - 保留 `⏱` 按钮（悬停显示；若已设置时间范围，可常驻显示小巧时间副行）。
   - 弹层内容包含：
     - 开始时间：`datetime-local` 输入框
     - 结束时间：`datetime-local` 输入框
     - 复选框：`开始时提醒`、`结束前 15 分钟提醒`
     - 校验提示：当 `startAt && endAt && endAt < startAt` 时提示“结束时间不能早于开始时间”。
     - 操作按钮：`清除全部`、`确定/完成`（确保弹层在 340px 窄窗口内不会溢出或被裁切）。
2. **时间范围格式化与状态样式**：
   - 同一天：`12-02 09:00 ~ 18:00`
   - 跨天：`12-02 09:00 ~ 12-03 18:00`
   - 仅开始：`12-02 09:00 起`
   - 仅结束：`截止 12-02 18:00`
   - 状态计算（建议定时每 30~60 秒刷新一次状态，或随交互重算）：
     - `is-ongoing`（进行中）：`startAt <= now && (endAt == null || now <= endAt)`
     - `is-overdue`（已过期）：`endAt != null && now > endAt && !completed`
     - 默认（未开始/仅设开始未到时间）：中性浅灰。

### 3.2 Rust 后端提醒调度与导出（`src-tauri/src/scheduler.rs`、`src-tauri/src/storage.rs`）
1. **通知去重键升级**：
   - 原 `FiredSet` 仅按 `todo.id` 去重，同一条任务无法既在“开始时提醒”又在“结束前提醒”。
   - 改为按复合 key 去重，例如：`format!("{}:start:{}", t.id, start_at)`、`format!("{}:end15:{}", t.id, end_at)`、`format!("{}:legacy:{}", t.id, reminder_at)`（这样用户修改时间后也能按新时间重新触发提醒）。
2. **触发条件**：
   - 仅针对未完成任务（`!t.completed`）：
   - 若 `notify_on_start` 为 `true` 且 `start_at <= now`（且未过期太久，或按当前逻辑 `<= now` 触发一次）：发送通知 `"任务开始：<text>"`；
   - 若 `notify_before_end` 为 `true` 且 `end_at - 15 * 60 * 1000 <= now` 且 `now <= end_at`：发送通知 `"即将到期（15分钟内）：<text>"`；
   - 若存在旧版 `reminder_at <= now`：继续兼容触发 `"<text>"`。
3. **Markdown 导出兼容（`storage.rs`）**：
   - `export_markdown` 同步输出时间范围信息（如 `(09:00 ~ 18:00)`）。

---

## 4. 验收与自检要求（致编码 Agent）

完成修改后请执行：
1. 前端：`npx tsc --noEmit && npm run build`（0 错误）。
2. Rust：`cargo test`（需新增**时间范围通知触发与去重**、**旧版无新字段 JSON 反序列化兼容**的单元测试，确保全部通过）。
3. 打包：`cmd /c "npm run tauri build -- --no-bundle"` 生成最新 `desk-memo.exe`。
4. 完成后提示用户切回架构师 Agent 进行代码审查与验收。
