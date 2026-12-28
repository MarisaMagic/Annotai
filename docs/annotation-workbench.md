# 图像标注工作台（A 方案重构）

重构对象是 `annotation/gui` 原生插件。沿用已确认的A方案布局，不替换数据核心，不增加WebView或常驻服务。

## 本机最快试用

在仓库根目录启动：

```powershell
.\Start-Annotai.cmd -Annotation
```

1. 在原生项目入口选择 **添加项目／打开项目**，选择图片项目目录。
2. 新项目草稿页点击 **开始标注当前项目**：创建同项目空会话并打开标注，不发送消息、不调用模型。已有会话可从右侧 `+` 或命令面板 **标注：打开图像标注工作台**进入。
3. 已有 `.annotai` 自动读取；没有标注数据时，点击 **在当前项目启用标注**才创建。右侧不再要求输入另一个项目文件夹，也不自动扫描全部图片。

左侧会话、文件、终端、Agent与标注始终绑定同一个原生工作区。项目内图片子目录或明确授权的外部图片作为「添加图片」的数据来源，不作为第二个项目。

当前本机已准备：

| 项目 | 本机位置 | 内容 |
|---|---|---|
| 高速公路演示 | `.runtime/examples/highway-demo` | 12张原型图片，可编辑的演示框，非模型结果或正确答案 |
| Songdo真实流程结果副本 | `.runtime/examples/songdo` | 两张4K横竖图、13个已有检测流程结果的新导入副本，非真值 |

**当前本机建议直接试用独立目录：** `C:/Users/user/AppData/Local/Temp/opencode/annotai-native-project-entry-06`。这里已准备相同的两张Songdo原图及13框新导入副本，位于Git仓库之外，已用真正随附后端验证原生项目入口。

示例也通过原生「添加项目」选择目录，然后在草稿页开始标注；不再在别的项目右侧加载示例。上表仓库内目录受原生Git项目根解析影响，若草稿显示Annotai仓库根，请不要将其误认为已进入示例子目录；可以选择上述独立目录，或用脚本`-Destination`复制到仓库外。Songdo副本不带原项目历史/保护；原始历史和人工保护仍保留在原验证项目。示例编辑会真实保存，脚本绝不重置已有成果。Temp副本仅为本机试用，请将需要长期保留的成果复制/导出到自己保管的目录。

其他本机/新目录可使用：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/annotation-example.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/annotation-example.ps1 -Kind songdo
# 如默认目标已存在，指定新的目标，不要删除有修改的项目：
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/annotation-example.ps1 -Destination D:/my-examples/highway-copy
# 已有授权本机素材时显式验证示例准备（不属于可移植 TestGui）：
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/annotation.ps1 -Action TestExample
```

脚本仅复用当前已有、获准的本地图片、原型演示数据和既有检测产物，缺失时明确失败；不下载、不推理、不安装包、不读凭据。图片没有被打包进Git或获得额外分发授权。

## 操作

- 顶栏：选择、平移、画框、类别、撤销、标注显隐、缩放、适应窗口、原图坐标比例、跟随、对象。
- `V/H/R`切换工具，`E`显隐，`0/Home`适应，方向键翻图，`Delete`删除，`Escape`取消，`Ctrl+Z`撤销最近尚未撤销的人工记录。只在画布上下文捕获，不占聊天输入/字段/终端按键。
- 滚轮以鼠标位置缩放；拖动后松开提交一次。保存失败保留草稿，画布显示「重试」「取消修改」，沿用原来的稳定提交与先查结果再重试机制。
- 点击框标签或对象列表可选择；对象侧栏提供类别显隐、改类、删除、来源/保护和安全历史撤销。
- 项目低频操作在右上 `…` 菜单。「添加或打开项目」调用原生项目选择器，不改变当前编辑器根目录。旧项目格式只能显式升级，打开不自动迁移。
- 管理位置默认当前项目 `.annotai`；高级标注存储设置可显式选择其他管理目录（工作区根不变）。选择按服务/项目保存在私有客户端，GUI与Agent共用；存在未解决人工保存或手势时拒绝切换位置。
- 同一桌面进程的窗口共用临时草稿持有记录，管理位置改变被统一校验。若外部窗口改变选择，当前手势/保存保留，安全空闲后重新协调；不将跨进程的外部程序或直接文件操作宣称为受此锁保护。
- 切换项目/会话保留原会话未解决的保存，不将草稿带到新项目；三个编辑会话均被草稿占用时拒绝开第四个，不静默丢弃。未保存草稿仍不保证跨应用退出持久化。
- 缩略图为单行，编号、当前选中态明确。普通12张示例按文件路径排序。元数据每段最多200张，段内排序、跨段仍为核心游标顺序；不声称大型项目全局文件名排序。解码图片仍仅缓存当前窗口≤8张。
- 导出前显示**当前图片窗口**的精确图片数（最多8张），导出到新目录；不是全项目，也可能多于屏幕上同时放得下的缩略图数。manifest继续区分失败、未处理和空结果，不宣称质量。

## 状态与协同边界

- 类别颜色由稳定类别ID确定；密集框不丢几何，文字最多80条并避让，选中标签优先。
- 置信度仅展示已有真实`origin.model_score`。人工修改显示「人工」，不把旧分数当当前几何置信度；详细来源保留。
- 默认跟随真实Agent提交事件（受会话、项目、源版本约束）。手动选图/缩放/改框退出跟随，可显式恢复；不抢标签焦点，不覆盖草稿或未知保存。当前跟随定位范围为已载入的元数据段，未载入目标不会猜测文件或扫描整个项目。
- 没有真实review记录就不伪造「已确认」「待复核」。没有托管任务协议就不画假的任务进度、暂停/播放。候选审批、完整任务托管、双向引用、多级标签仍按原路线后续开发。
- 原图坐标1:1不保证预览是原图分辨率；当前仍使用有界预览，小目标细节可通过受控裁剪工具查看。

## 本轮证据与未关闭项

原生截图、输入脚本、进程结果和测量位于忽略目录 `.runtime/verification/annotation/`，主要为 `refactor-native-*`。同图1440×900、对象栏、欢迎页、4K横竖图、窄窗、英文1.5×均使用真实桌面渲染，不是HTML截图。左侧空会话是隔离fixture，不是LLM会话。

最终完整回归报告为 `refactor-regression-03/report.json`：core、GUI、脚本、wrapper、launcher、isolation、acceptance contract、owned process八组均PASS，所有自有进程清理已确认；状态仍为 `REGRESSION_PASS_ONLY`，不是整阶段或产品验收通过。独立本机素材示例验证`TestExample`也已通过。物理OS键鼠、Windows IME/原生文件选择器、跨显示器尚未验证；桌面200MiB内存目标及真实LLM自然语言链路仍是单独门禁。官方环境不修改，不复制凭据、不调用收费模型。

最终同图与对象栏原生截图：`refactor-final-main-18.png`、`refactor-final-inspector-18.png`。这是实现者对照通过，不代替用户认可。

### 本轮补充测量

同机同配置、顺序运行18秒、1440×900/DX12/offscreen，按PID与创建时间采样Windows Private WS：

| 场景 | 样本数 | 采样峰值 |
|---|---:|---:|
| 不加载标注插件 | 19 | 254.2 MiB |
| 加载插件、欢迎页 | 20 | 269.4 MiB |
| 打开12图项目及对象栏 | 20 | 273.4 MiB |

证据 `refactor-memory-{baseline,welcome,project}-10.memory.json`。这些是一次采样峰值下界，不是完整峰值或严格因果归因；没有工作集裁剪。基线本身已超200MiB，不能归咎于本轮画布，也不能因此免除性能门禁；本轮没有扩大到重写宿主。

实际原生tool callback证明：`refactor-native-follow-09.png`随真实本地提交切到竖图；`refactor-native-takeover-09.png`人工返回横图后，第二次提交不抢图。对应`refactor-follow-*.proof.json`保留工具请求、提交结果与元数据。该peer不是随附后端或LLM。

实际原生编辑结果通过独立读取器核对：`refactor-workflow.verified.json`记录改框、改类、新建、删除、撤销、重开后6框与8图25框COCO导出。只修改本轮新建演示项目；随后通过受控Human操作恢复其5个原演示框并保留完整历史与导出，不清库。

`refactor-native-resize-13`及`refactor-resize.history.json`进一步验证原生角点缩放、安全撤销回精确小数坐标、画布R快捷键和Escape取消。`refactor-native-dense-12`为1000个机械框的绘制探针：全部几何保留，缩小后不堆叠文字，选择或放大再显示标签，不是模型质量证据。

`refactor-native-manual-17`与`refactor-manual.verified.json`记录真实菜单输入路径索引、新建中文类别、手工画框以及重开后的保护状态。前两轮native脚本暴露了路径菜单未映射问题，已用生产回调测试RED→GREEN修复，不以脚本进程退出0作为业务通过。

独立代码审查发现并修复：历史读取失败不得撤销旧缓存；索引应从核心重读浏览段并拒绝旧版本通知；刷新保持当前图所在段与导出窗口；标签避让选中手柄；非当前图片冲突应保留提示而非当成功跟随；本机真实素材示例验证应显式开启、不阻断新克隆的通用回归。跟随目前支持单图`apply/apply_file/undo`成功结果，COCO批量导入不声称跨图跟随。

## 原生项目入口整合（2026-12-28 补正）

修复此前「左侧A项目、右侧另开B目录」的产品整合错误。`project-entry-existing-02`证明当前会话自动读取；`project-entry-draft-03`证明草稿页创建同目录空会话；`project-entry-not-enabled-04`与`project-entry-enable-04`分别证明未启用只读和显式启用。

`project-entry-real-backend-06`使用全新隔离profile和真正随附2.6.4后端（独立私有端口），不是模拟peer。草稿页入口建立空会话后自动打开原有13框项目；后端会话清单中两会话工作目录相同，费用/所有token为0。此项证明项目入口和session.create互通，不代表LLM、实际后端工具registry或自然语言链路通过。

`project-entry-advanced-09`实际操作高级存储菜单并显式启用新管理位置，随后原生Agent工具`annotai_dataset open`省略管理位置仍打开相同canonical目录。`project-entry-artifacts.verified.json`核对了此事实，以及未启用不创建库、明确启用才创建库。该工具验证仍使用本地认证peer，非真实LLM。

项目入口独立review发现5项Important（只读绕过、初始化等待期间管理选择改变、missing/loading未协调、跨窗口草稿锁、空会话重试ID丢失）和1项设置错误不可见；均补生产模块失败用例后修复。旧窗口保存的精确payload不受管理选择变化重定向。普通离线/草稿文字错误及切换其他草稿不会丢失未知创建ID；仅回收已解决且已关闭草稿的记录，未知记录达32项时明确拒绝。

最终原生修复复验为`project-entry-draft-final-12`、`project-entry-real-backend-13`、`project-entry-advanced-final-13`；最终完整回归`project-entry-regression-06/report.json`八组PASS，仍仅是`REGRESSION_PASS_ONLY`。中间完整回归03发现旧core测试夹具并发目录命名碰撞，增加测试专用原子序号；04的120项core全绿但后代清理超2秒，保持FAIL记录、未放宽生命周期门禁；05和06重跑全绿且清理确认。

注意原生「新会话」可能按Git项目根而非先前会话子目录建立草稿；标注始终使用草稿界面显示的实际工作区，不覆盖原生选择，不猜测用户要哪个子目录。图片子目录请作为数据来源添加。原生系统目录选择器的物理输入仍需人工试用，不能把调用了host picker等同完整物理验证。
