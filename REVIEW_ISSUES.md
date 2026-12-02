# Desk Memo 代码审查问题清单与整改要求

> 本文档由架构师 Agent 审查生成，供编码 Agent 逐项修复并验证。

---

## 一、 审查结论概述

- **前端构建**：`npx tsc --noEmit && npm run build` 已实测通过（0 错误）。
- **Rust 编译与实测**：当前本机缺少 C 链接器（`gnu` 缺 `dlltool.exe`，`msvc` 缺 `link.exe`），暂未完成 `cargo test` 与 `npm run tauri dev` 实测。
- **需修复项**：共发现 **4 项问题（2 项高优先级、2 项中优先级）**，请按以下要求逐一整改。

---

## 二、 问题清单与具体修改要求

### 问题 1：【高优先级】Rust 单元测试缺少 `Timelike` trait 导入，导致 `cargo test` 编译失败
- **位置**：
  - `src-tauri/src/storage.rs` 第 2 行
  - `src-tauri/src/storage.rs` 第 202–207 行（`start_of_day_normalizes_to_midnight`）
- **原因**：测试代码调用了 `dt.hour()`, `dt.minute()`, `dt.second()`，但文件顶部仅导入了 `chrono::{Datelike, Local, TimeZone}`，缺少 `Timelike`。
- **修改要求**：
  - 在 `src-tauri/src/storage.rs` 第 2 行补全 `Timelike` 导入：`use chrono::{Datelike, Local, TimeZone, Timelike};`。

---

### 问题 2：【高优先级】缺少 Tauri 2 `capabilities` 权限配置文件
- **位置**：`src-tauri/capabilities/`（目录不存在）
- **原因**：Tauri 2 默认启用细粒度权限控制（ACL）。当前项目未配置 `capabilities/default.json`，可能导致前端调用 `getCurrentWindow().hide()`，以及通知、全局快捷键、开机自启等插件在运行时被拒绝权限。
- **修改要求**：
  - 新增 `src-tauri/capabilities/default.json`，为 `"main"` 窗口声明本应用所需的全部 Tauri 2 核心及插件权限，包括但不限于：
    - `core:default`
    - `core:window:allow-hide`、`core:window:allow-show`、`core:window:allow-set-focus`、`core:window:allow-start-dragging`
    - `notification:default`
    - `global-shortcut:default`
    - `autostart:default`
  - 确认 `src-tauri/tauri.conf.json` 中能正确识别该 capability（Tauri 2 默认自动加载 `capabilities/*.json`，如有需要可在 `security.capabilities` 中显式关联 `"default"`）。

---

### 问题 3：【中优先级】窗口位置与尺寸未在移动/缩放时持久化
- **位置**：
  - `src-tauri/src/models.rs` 第 29–32 行（`window_x`, `window_y`, `window_width`, `window_height`）
  - `src-tauri/src/lib.rs` 第 68–78 行
- **原因**：应用启动时会读取并恢复窗口位置和尺寸，但前后端均未监听窗口移动或缩放事件来更新配置，导致每次重启都会重置回默认居中位置和默认宽高。
- **修改要求**：
  - 在窗口发生移动（`WindowEvent::Moved`）或缩放（`WindowEvent::Resized`）时（建议做适当防抖，或在节流后写入），将最新的逻辑坐标和逻辑尺寸更新到 `AppState` 并调用 `storage::save` 持久化。
  - 注意过滤最小化/隐藏时的无效坐标（如极小负坐标或宽高为 0 的状态）。

---

### 问题 4：【中优先级】全局快捷键呼出行为不一致 & 内存/磁盘状态不同步
- **位置**：
  - `src-tauri/src/lib.rs` 第 36–43 行
  - `src-tauri/src/window_win32.rs` 第 207–211 行
  - `src-tauri/src/scheduler.rs` 第 130–153 行
  - `src-tauri/src/tray.rs` 第 58–62 行
- **原因**：
  1. 按 `Ctrl + Shift + Space` 时仅调用了 `window_win32::show_and_focus(&win)`。当窗口处于“贴合桌面层（`embed_in_desktop`，带 `WS_EX_NOACTIVATE` 且挂载在 `WorkerW` 下）”时，若不解除桌面挂载或切换为临时置顶，窗口仍可能被其他应用遮挡且无法获得键盘输入焦点。此外 `win.emit("memo://toggle-show", ())` 在前端无任何监听，属于无效事件。
  2. `scheduler.rs` 在跨天自动归档时只读写了磁盘文件，未同步更新 `AppState` 中的 `Mutex<AppData>`，存在被后续 `save_data` 覆盖的风险。
  3. `tray.rs` 退出分支执行 `let _ = storage::save(&storage::load());` 属于无意义的读盘再写盘，未落盘 `AppState` 内存中的最新数据。
- **修改要求**：
  1. 优化全局快捷键 `Ctrl + Shift + Space` 的响应逻辑：若窗口当前处于贴桌面模式，呼出时应临时脱离桌面层并置顶（同步更新前端 `pinned` 状态或通知前端），确保窗口可见且输入框真正获得焦点；移除无用的 `memo://toggle-show` 事件。
  2. 统一由 `AppState` 作为后端唯一事实来源：`scheduler.rs` 跨天归档和 `tray.rs` 退出保存均应通过 `app.try_state::<AppState>()` 加锁读取/更新内存状态后再调用 `storage::save`（注意避免死锁，锁内不要再嵌套调用会重新加锁的 command）。

---

## 三、 整改完成后的交付要求

请编码 Agent 在完成上述 4 项修改后执行：
1. 前端检查：`npx tsc --noEmit && npm run build`（确保 0 错误）。
2. Rust 检查：若所在环境具备 C 链接器，执行 `cargo check` 和 `cargo test` 并附上完整输出；若仍受本机链接器限制，请如实说明，但需人工逐行核对 Rust 语法、导入和类型签名确保无误。
3. 在回复中列出本次修改的文件清单与逐项修复说明，并提示用户切回本架构师 Agent 进行二次验收。

---

## 四、 三次验收补充（WinLibs 环境实测 `cargo test` 暴露的新问题）

> 外部全部 Rust 依赖已编译通过，在编译 `desk-memo` 本身时发现以下问题：

### 问题 5：【高优先级 · 阻断编译】`scheduler.rs` 存在多余右括号语法错误
- **位置**：`src-tauri/src/scheduler.rs` 第 26 行
- **报错信息**：
  ```text
  error: unexpected closing delimiter: `)`
    --> src\scheduler.rs:26:34
  pub struct LastDay(pub Mutex<i32));
                                   ^ unexpected closing delimiter
  ```
- **修改要求**：修正为 `pub struct LastDay(pub Mutex<i32>);`。

### 问题 6：【高优先级 · 潜在编译风险】检查并补全 `tauri::Emitter` 导入
- **位置**：`src-tauri/src/lib.rs`、`src-tauri/src/scheduler.rs`、`src-tauri/src/tray.rs`、`src-tauri/src/window_win32.rs`
- **说明**：上述文件均调用了 `.emit(...)`，在 Tauri 2 中需要导入 `tauri::Emitter`。请编码 Agent 修复问题 5 后，立即在本机注入 WinLibs PATH 执行 `cargo test` 验证完整编译与全部单元测试通过：
  ```powershell
  $env:Path = "<path-to-mingw64>\bin;$env:Path"
  cd desk-memo\src-tauri
  cargo test
  ```

---

## 五、 上机实测反馈：双屏环境切换“贴桌面 / 置顶”跳屏与消失问题（Bug 7）

> 本节为用户运行 `desk-memo.exe` 后的双屏实测反馈，请编码 Agent 按以下方案修复并重新构建 `desk-memo.exe`。

### 问题 7：【高优先级 · 实测 Bug】多显示器下切换“贴桌面 / 置顶”时窗口跳屏、消失且任务栏出现标签
- **现象**：
  1. 在双屏环境下，点击“切换为贴桌面”后窗口直接消失，需要点击任务栏里的应用标签，窗口才从另一块屏幕出现。
  2. 点击“切换置顶”虽然不消失，但也会跳到另一块屏幕。
- **根因分析**（位于 `src-tauri/src/window_win32.rs`）：
  1. **坐标系错乱导致跳屏**：`embed_in_desktop` 调用了 `SetParent(hwnd, workerw)`，`detach_from_desktop` 调用了 `SetParent(hwnd, NULL)`。在多显示器环境下，`WorkerW` 覆盖整个虚拟屏幕（副屏在主屏左侧时虚拟屏幕原点为负坐标，如 `(-1920, 0)`）。`SetParent` 会强行把屏幕坐标和 `WorkerW` 客户区坐标混用，导致每次切换都横向偏移整块屏幕宽度。
  2. **Win11 `WorkerW` 子窗口遮挡/裁剪**：在 Windows 11 新版桌面及多屏下，带毛玻璃透明效果的 WebView2 窗口作为 `WorkerW` 子窗口挂载时，极易被壁纸层遮挡或移出可见区域。
  3. **任务栏图标未刷新**：修改 `GWL_EXSTYLE`（`WS_EX_TOOLWINDOW`）后未调用 `SetWindowPos(..., SWP_FRAMECHANGED)`，导致任务栏应用标签依然残留。

- **修改要求**（聚焦 `src-tauri/src/window_win32.rs`）：
  1. **移除 `SetParent(hwnd, WorkerW)`**：不再改变窗口的父子层级，始终保持顶层窗口坐标系，彻底消除多屏坐标偏移。
  2. **改用“保持位置 + `GWLP_HWNDPARENT` Owner / `HWND_BOTTOM` + 刷新框架”方案**：
     - 在 `embed_in_desktop` 与 `detach_from_desktop` 切换前，先通过 `GetWindowRect(hwnd, &mut rect)` 记录当前屏幕绝对坐标 `(rect.left, rect.top)` 与宽高。
     - **贴桌面模式**：
       - 设置扩展样式 `WS_EX_TOOLWINDOW`（注意：**不要再加 `WS_EX_NOACTIVATE`**，否则影响用户直接在桌面点击勾选待办），并通过 `SetWindowPos` 带上 `SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE` 刷新窗口框架，确保任务栏不显示标签。
       - 如需防止 `Win + D` 最小化，可尝试用 `SetWindowLongPtrA(hwnd, GWLP_HWNDPARENT, progman_or_shelldll_host)` 设置 Owner（注意：`GWLP_HWNDPARENT` 对顶层窗口只设 Owner 而不改变坐标系，比 `SetParent` 安全；若不用 Owner，至少保证不改父窗口）。
       - 将窗口置于 Z 序最底层：`SetWindowPos(hwnd, Some(HWND_BOTTOM), rect.left, rect.top, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW)`，显式传回原屏幕坐标 `(rect.left, rect.top)`，保证窗口留在当前屏幕原位且不被遮挡/不跳屏。
     - **置顶模式**：
       - 清除/解除桌面 Owner（如有设置则设为 `0`），保持 `WS_EX_TOOLWINDOW`（不在任务栏显示多余标签）或按需刷新 `SWP_FRAMECHANGED`。
       - 调用 `SetWindowPos(hwnd, Some(HWND_TOPMOST), rect.left, rect.top, 0, 0, SWP_NOSIZE | SWP_SHOWWINDOW)`，同样显式锁定在原 `(rect.left, rect.top)` 屏幕坐标。
  3. **确保 `show_and_focus` 正常可用**：
     - 全局快捷键呼出时，先切到置顶模式并还原原屏幕位置，再调用 `show()` 和 `set_focus()`。

- **修复后验证与重打包要求**：
  1. 运行 `cargo test`（确保 7 项单元测试全部通过）。
  2. 运行 `cmd /c "npm run tauri build -- --no-bundle"` 重新生成 `src-tauri/target/release/desk-memo.exe`。
  3. 提示用户关闭旧的 `desk-memo.exe` 后运行新生成的 `desk-memo.exe`，并在双屏上实测“贴桌面 / 置顶”切换是否还会跳屏或消失。

---

## 六、 再次实测反馈：移除 `set_owner(WorkerW)` 避免 Win11 下窗口仍消失（Bug 8）

### 问题 8：【高优先级 · 实测 Bug】`set_owner(hwnd, find_desktop_host())` 导致切换“贴桌面”后窗口仍然消失
- **原因**：在 Windows 11 上，`find_desktop_host()` 找到的 `WorkerW` 位于桌面图标/壁纸特殊层级，将其通过 `GWLP_HWNDPARENT` 设为窗口 `Owner` 后再执行 `HWND_BOTTOM`，会导致窗口被桌面壁纸层遮挡或判定为隐藏，表现为点击“切换为贴桌面”后窗口直接消失。
- **修改要求**（`src-tauri/src/window_win32.rs`）：
  1. **彻底移除 `find_desktop_host()` 与 `set_owner(hwnd, host)` 调用**，不要再将 `WorkerW` 或 `Progman` 设为窗口的 Parent 或 Owner。
  2. `embed_in_desktop` 仅保留纯顶层窗口的最底层放置逻辑：
     - 读取当前屏幕绝对坐标 `GetWindowRect(hwnd)`（`(x, y)`）；
     - 设置 `WS_EX_TOOLWINDOW`；
     - 调用 `SetWindowPos(hwnd, Some(HWND_BOTTOM), x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED)`，将窗口稳稳置于当前屏幕原位置的最底层（不遮挡其他窗口，也不被 `WorkerW` 吞没）；
     - 调用 `show_no_activate(hwnd)`。
  3. 重新执行 `cargo test` 与 `cmd /c "npm run tauri build -- --no-bundle"` 生成新的 `desk-memo.exe`。
