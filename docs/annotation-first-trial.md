# 第一阶段框标注试用与验收

**界面更新（2026-12-28）：** 原调试式编辑面板已按A方案重构为原生工作台。
当前操作与可直接打开的示例见[工作台试用](annotation-workbench.md)。下文原有
数据与LLM验收记录保留；新界面不自动关闭既有未验收项。

**项目入口补正：** 当前通过原生添加/打开项目进入；标注面板自动使用该会话工作区，
不再独立输入项目路径。下文历史`Initialize/Open project`双路径弹窗步骤已由
「只读自动加载／在当前项目启用标注」取代，管理目录仅在高级设置中选择。

**交付状态：IMPLEMENTED_WITH_ACCEPTANCE_GAP。整里程碑未通过。**
2026-12-28：整变更审查及最后一轮限定复审已完成，修复提交 `0464410`
获准作为 **非 LLM 本地试用的代码就绪版本**。这项批准不关闭下述实际 LLM、
物理交互、内存性能和历史保全门禁。主 Agent 已另行重跑八组完整回归，全部通过；
报告仍为 `REGRESSION_PASS_ONLY`、`milestone_accepted:false`。
这是第一阶段的可选试用，不是五阶段产品完成声明。原生编辑、核心可靠性、
COCO 和真实本地检测已有证据；随附私有后端 **0 integrations / 0 connected**，
尚未验证实际 backend registry 或一次获准的自然语言 LLM→工具→核心→画布会话。
独立 MCP peer、真实 CPU 检测和脚本输入都不能替代这个门禁。不自动登录、
复制正式版凭据、选择供应商、安装推理包或产生模型费用。

## 构建与源码交付边界

仓库根目录运行；先按 [README](../README.md#初始化)准备获准的私有工具链：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/annotation.ps1 -Action Build
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev.ps1 -Annotation
```

`scripts/dev.ps1`、`Start-Annotai.cmd` 和现有快捷方式默认仍不加载标注。
`-Build` 只构建桌面，core 请单独构建。缺少固定路径 core/插件时，标注启动在
后端启动前明确失败；不从 PATH 回退。桌面和 core 的二进制、模型和图片均不入 Git。

当前 outer 的 `opencode/` gitlink 指向 **`869885d14d`**，包含画布取消事件的
`Drag::cancelled()` 转发修复；本机已重建并有原生 RED→GREEN 证据。旧桌面不能
当作安全取消的版本。**该源码提交仍未推送**，直接分享外层提交可能无法递归获取。
只有用户批准发布后，按 [GitHub 工作流](github-workflow.md#commit-and-push-desktop-changes)
先在子仓库审查并发布 `HEAD:refs/heads/annotai/source`，核对远端可获取精确提交，
再发布外层 gitlink/`annotai/dev`。不要推送到官方 upstream。此任务未执行 push/merge/release。

## 不用模型的最短试用

1. 命令面板 **Annotation: Open box editor**。浏览普通目录不会自动建项。
   **Initialize** 才建项；**Open project** 只打开已存在项目。第一框输入图片工作区，
   第二框默认 `.annotai`，可选获准的其他可写管理位置；原图按路径引用。
2. **Add images…** 用本机文件选择器，或 **Paths…** 输入明确的换行分隔路径
   （每批 ≤200，不是扫描全部目录）。图片列表每页 8 张，同名图看 ID 前缀与完整路径。
3. **New class** 建类；**draw** 拖画松开保存一次。**select** 移动/角点缩放，
   **Apply class to box** 改类，**Delete box** 删除，**History / undo** 选定一次历史撤销。
   **pan / Fit / 1:1 raw / +/-** 改视口，不改原图坐标。
4. 画布聚焦才处理 Delete/Escape/方向键，输入框/对话区保留文字按键。
   Escape 或 **Cancel draft** 取消。失败保存保留草稿和稳定提交 ID；先用 **Retry**
   查 durable outcome，勿盲目生成新批次。不确定草稿不跨应用退出持久化；已提交成果会保留。
5. 退出自己打开的试用窗口，再重开同一项目，核对框/来源/版本/保护。
   **Export visible COCO** 只导出当前可见图片页到**新目录**，没有参考标签也能导出。
   阅读 `manifest.json` 的 selected/exported/failed/unprocessed/processed_empty，
   `quality_verified:false` 不是错误，也不是质量通过。不要把未处理/失败当负样本。

编辑、重开和导出不需要 Python、检测模型或 LLM。导入使用已有 Agent dataset
显式映射路线（[操作契约](../annotation/gui/README.md#import-recipe)），本阶段没有第二套
GUI 导入器；没有 LLM 时仍可使用受控 core 接口，但不声称这完成自然语言验收。
真实检测请另读[本地示例](annotation-model-example.md)，只有已授权环境/权重/图片可执行。
画布翻图不自动向模型发送图片；`annotai_view` 是显式图像外发，需另获许可。

当前新项目为格式 **4**。旧 v1–v3 保留其原有读取能力，写入前须经 core
`project.upgrade` 显式升级（传匹配项目 ID 和原管理位置）；GUI 不自动升级。
迁移004只增加可空提交时间列，旧历史/提交保留 **Unknown time**，不猜测旧日期。
新历史显示 RFC3339 UTC 提交尝试时间；它不保证精确落盘时刻或可信时钟顺序。
普通打开可对已确认格式的数据库执行 SQLite 自带崩溃回滚，这不是模式升级；
无写权限而需要回滚时报 `recovery_required`，保留数据库及其 journal，修复授权后重开，
不要删除 journal。未知/更高/修改过的模式不尝试可写恢复。

GUI 自身 Paths/Add images 的索引完成会重新核对选中源；拖动中缩放/Fit/1:1/Home
取消该手势而不保存。Agent 更新在手势或保存占用期间保留待刷新项，安全空闲后消费，
不抢焦点、不重绑旧草稿至新图片 token。

## 自动化回归与退出契约

```powershell
# 必须换成已授权、已存在的解释器绝对路径；不会自动寻找/安装 Python
powershell -NoProfile -ExecutionPolicy Bypass -File tests/annotation/acceptance.ps1 `
  -PythonPath 'D:/authorized/env/python.exe'
# 明确只要回归门禁，而非整里程碑：
powershell -NoProfile -ExecutionPolicy Bypass -File tests/annotation/acceptance.ps1 `
  -Scope Regression -PythonPath 'D:/authorized/env/python.exe'
# 只生成未执行计划，仍返回 3：
powershell -NoProfile -ExecutionPolicy Bypass -File tests/annotation/acceptance.ps1 -PlanOnly
```

默认在忽略的 `.runtime/verification/annotation/acceptance-<随机值>` 创建全新证据目录
和自有 `temp`，可用 `-EvidenceDirectory <新路径>` 明确选择。已有目录拒绝覆盖。
报告记录每套件的命令、退出码、耗时、stdout/stderr、七场景和未关闭门禁。
自动执行 core、GUI、Python helpers/checker、wrapper、launcher、isolation、自身契约和
owned-process 生命周期测试。`PythonPath` 只接受现有 drive-absolute（`D:/...`）或
普通 UNC（`\\server\share\...`）文件路径，规范化后的完整路径同时用于启动和报告；
拒绝 `D:relative`、`/current-drive-root`、设备命名空间和 PATH 查询。

执行层支持 **Windows PowerShell 5.1 / .NET Framework** 及项目私有 **pwsh**，两者均实际
执行生命周期与契约测试；不是依赖仅新 .NET 才有的 `Kill(true)`。小型 tests-only C# helper
创建自有匿名、不可继承的 Windows job（kill-on-close，不允许 breakaway），以 suspended
创建套件，记录 PID/OS birth 后加入 job，成功才 resume。无法保证 containment 时不执行
子程序，只终止仍 suspended 的自有句柄。没有全局进程管理器或可替换套件清单的参数。

每套件默认运行上限 **600000ms**、父进程退出后的后代收尾 **2000ms**、清理核验
**10000ms**。超时只终止该 job/后代，以 job active-count=0 和父进程句柄 wait 验证清理，
不按用户名、进程名或递归 PID 猜测终止。最后关闭自有 job 句柄提供 kill-on-close 兜底。
若清理无法在期限内确认，报告 FAIL/`cleanup_complete:false`，不会声称已 reap。
输出从创建时直接写入新文件，没有等待 pipe EOF 的 `.Result`；父进程退出但后代保留
输出句柄也有明确 `descendant_drain_timeout`，保留已获得字节并标注 `logs_partial:true`。
`report.json` 在套件启动前、suspended PID/birth 获得后和最终清理后写入，记录
`reason`（completed/nonzero_exit/start_failure/run_timeout/descendant_drain_timeout 等）、
`pid`、`birth_filetime`、`process_started_utc`、`cleanup_complete`、
`active_processes_after_cleanup`、`logs_closed`、`logs_partial` 和错误；失败启动的 PID/exit 为 null。

| 退出码 | 含义 |
|---|---|
| 0 | **仅显式 `-Scope Regression` 且所有套件成功**。报告 `REGRESSION_PASS_ONLY`，`milestone_accepted:false`。不是全验收。 |
| 1 | 套件或前置条件失败；已创建目录时写 FAIL 报告。参数绑定/目录预约拒绝可能在报告创建前终止。 |
| 3 | 默认 Milestone 的自动检查全绿，仍有独立 native/LLM/保全门禁；或 PlanOnly 未执行。绝不静默跳过后返回全绿。 |

本脚本**没有一键全里程碑 PASS 模式**，也不接受 `-SkipModel` 把缺口洗成通过。
运行环境可能把任意非零退出统一显示失败，应以 `report.json` 的明确退出契约和 stdout 为准。
脚本不读凭据、不调用模型、不操作官方服务，不运行以下破坏性前提不满足的历史检查：
`tests/runtime-acceptance.ps1` 只适用于全新空白私有 profile，**不可在已有会话运行或清空数据来通过**；
`tests/lifecycle-acceptance.ps1` 要求用户 Annotai 已停止，不能替用户关闭窗口来满足。

## 七场景证据（2026-12-28 开发试用，不是独立质量评估）

下表 PASS 是该行列出的证据层级，不自动关闭其他行/门禁；PARTIAL 和 BLOCKED 均未验收完成。
本地证据统一位于忽略的 `.runtime/verification/annotation/`，不含随产品公开的私有路径/会话。
详细审查记录在本地忽略的 `.superpowers/sdd/2026-12-27-annotai-first-annotation/task-{7,8,9,10}-report.md`。

| # / 规格场景 | 状态 | 已有实际证据与尚缺部分 |
|---|---|---|
| 1 普通目录与建项 | PASS（核心 + 原生脚本） | core no-init-on-open / alternate management；Task7 原生另存管理目录。Task10 `task10-same-basename.{png,json}` 和 `task10-no-model-reopen.{png,json}`：两个 `a/same.jpg` / `b/same.jpg`，分别横3840×2160/竖2160×3840，各一个 Human 框；重开后 native export **2选/2图/2框/r4/失败0/未处理0**，独立 literal checker 通过。不是物理输入证明。 |
| 2 真实自然语言委托 | **BLOCKED** | Task9 真 CPU YOLO11n：raw **41/48**，mapped **18/4**，首次实际采纳 **8/4**（另10冲突），重跑新增1，总13框。`task9-project/run-final/report.json`、`native-final.json`、`native-export-final`、`task9-final-native.png`；Task10 只读复核。**0连接私有集成，无实际 LLM、随附 registry 或自然语言工具链证明**。需要用户私有 provider/model 与本次图片/费用授权。 |
| 3 无模型操作 | **PARTIAL** | Task7 原生画/移/缩放/改类/Delete/撤销/取消/输入区聚焦/导出；Task10 新鲜无模型同名建框、重开与导出通过，未启动推理。物理键鼠、Windows IME/native picker、持续响应测试未做；实测进程内存超指导，见下节。 |
| 4 延迟、冲突和重试 | PASS（核心 + 原生回调） | 完整 conflict/recovery 测试；Task9 真 Human v2 机械移动，rerun 与 protected update 拒绝，重开同对象精确不变；最终 native export **2图/13框/r6，failed2且includedtrue**，保留最新冲突，不报已全部处理。不是精度修正或真实 LLM 重跑。 |
| 5 中断与无效数据 | PASS（核心进程 + 原生恢复） | recovery 原子提交/崩溃回滚真实 core child；坏图/无效框/错误类的完整回归。Task7 `task7-fix1-source-{error,resolved}` → `task7-fix1-recovery-a`：只改自有副本，拒绝旧 token，Cancel→reindex→新竖图保存 **r4/一条Human历史**。非整个桌面断电耐久性/未保存草稿持久化证明。 |
| 6 格式往返 | PASS（核心 + 原生回调 + 独立读取） | core 23 COCO 测试含独立小数样例；Task8 inspect/index/explicit bindings/import/export 实际 **1图/4框/r8**，独立 `verify-coco.js` 复核；Task9 **2图/13框/r6**；Task10 同名 **2图/2框/r4**。原始 JPG/权重哈希不变；无外部标签抓取。开发构造格式样例不是推理答案。 |
| 7 与现有环境共存 | **PARTIAL** | 新鲜 27 isolation +7 launcher（默认参数不变/缺core fail closed）；Task10 默认参数连接私有后端启动/退出，官方桌面原PID/start time不变，3文件 hash 与 controller只读快照一致，持久 user/machine PATH不变。截图使用 native harness scene，不是新真实对话；未发送模型。Dec19原 baseline service/config 差异保留，未重置；不声称历史baseline通过或全部官方数据均已hash。 |

Task10 fix1 最终 `task10-fix1-regression/report.json`：**112 core / 84 GUI / 38 script /
4 wrapper / 7 launcher / 27 isolation / 11 acceptance-contract / 28 owned-process 全通过**；
后续 whole-change fix wave 的 `final-fix-final-regression/report.json`：**120 core /
109 GUI / 38 script / 4 wrapper / 7 launcher / 27 isolation / 11 contract / 32 owned-process**
全部通过；新增真实 hot-journal 首次普通打开、格式4时间迁移、GUI自索引/手势缩放/
Agent待刷新回归。先前 `final-fix-regression` 因 wrapper 固定35条旧计数失败，已按新增
60/60恢复测试更新精确契约后完整重跑，未放宽断言。两轮记录均保留。
默认 scope 仍为 `ACCEPTANCE_BLOCKED`、`milestone_accepted:false`、exit3。
此前 `task10-final-v2-regression/report.json` 为显式 Regression scope 的 exit0/
`REGRESSION_PASS_ONLY`（非整阶段通过）；fix1 另用真实执行层 fixture 测成功/失败分类，
不是新增公开跳过选项。
wrapper 额外执行其原有嵌套构建/测试，
不重复累计为新测试数。实际 CPU 模型无需重复运行；生产推理代码未变，复核的是保留原始产物。

## 测量、限制与未关闭门禁

- **真实测量**：Windows，本机 ROG Strix G713PI，Ryzen 9 7845HX（12核24线程），
  42,104,528,896 bytes RAM；枚举 AMD610M/NVIDIA4070 Laptop 与虚拟显示适配器。
  原生 DX12 offscreen 1600×1100，单次两图、两个框，自有进程，无后端/推理；不是物理4K显示。
- `task10-same-basename.memory.json` **29样本**：PrivateWS peak **267,288,576 bytes
  (254.9 MiB)**、WS397,824,000、private commit366,129,152。
  `task10-no-model-reopen.memory.json` **20样本**：PrivateWS peak **274,698,240
  (262.0 MiB)**、WS404,090,880、commit378,363,904；退出竞态导致尾样本可能无值，不算零。
  WMI/进程采样仅快照峰值下界，不是完整生命周期峰值。
  **高于桌面200MB/200MiB指导，性能门禁未通过**；51MiB 是最多3会话的显式解码缓存预算，
  不包含 VM/host/GPU/进程。没有 EmptyWorkingSet、工作集裁剪或把二进制文件大小当 resident。
  GPU实际驻留、core子进程总开销、拖动延迟/p95/持续压力均未知，不能拿适配器显存大小替代。
- 当前可安全控制的工具仅支持原生 harness/浏览器，不具备不打扰用户应用的物理 OS输入、
  IME候选窗/native picker 驱动证据；这些保留待人工试用，脚本输入中文不等于Windows IME。
- 原图读取32MiB、解码128MiB、预览编码450000 bytes自适应；GUI可能缩到1024级，
  raw尺寸/坐标始终独立显示。非identity/未知EXIF拒绝编辑，不谎称映射支持；超预算明确拒绝，
  不截前1000框伪装完整。已实测32MiB+1失败及5760→4096解码，完整原图细节/所有EXIF仍非已验收。
- 只有用户配置的私有 provider/model 及明确图像/费用授权才能关闭自然语言门禁；
  必须实际证明随附后端 registry discovery/call、LLM选择并运行脚本、收到图像、调用工具、
  native画布人工修改、真实会话重跑保护和独立导出读取，不能用 peer 或预生成回复补齐。
- 官方保全仅只读比对授权文件/进程；原Dec19 baseline不变，不停止官方或用户窗口、不迁移会话。
  原图/权重/来源许可见[模型示例](annotation-model-example.md#evidence-level-and-remaining-acceptance-gate)。
  两张Songdo开发图及近重复样本不进入后续独立质量集，弱小检测器的输出不是准确率证据。

独立整变更审查与限定复审已批准非 LLM 本地试用代码。下一步需要用户在 Annotai
私有实例中配置获准的 provider/model，并明确实际图片和费用授权，才能开展真实
自然语言与随附后端 registry 验收；物理试用和性能门禁另行验证。未授权发布前只保留本地提交。
