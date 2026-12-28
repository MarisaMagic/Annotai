# 图像标注工作台（A 方案重构）

重构对象是 `annotation/gui` 原生插件。沿用已确认的A方案布局，不替换数据核心，不增加WebView或常驻服务。

## 本机最快试用

在仓库根目录启动：

```powershell
.\Start-Annotai.cmd -Annotation
```

进入一个会话，命令面板选择 **标注：打开图像标注工作台**（原英文命令仍可用），点击欢迎页 **打开高速公路示例**。

当前本机已准备：

| 项目 | 本机位置 | 内容 |
|---|---|---|
| 高速公路演示 | `.runtime/examples/highway-demo` | 12张原型图片，可编辑的演示框，非模型结果或正确答案 |
| Songdo真实流程结果副本 | `.runtime/examples/songdo` | 两张4K横竖图、13个已有检测流程结果的新导入副本，非真值 |

Songdo用欢迎页「打开项目」，输入上表目录的绝对路径，管理目录留空。副本不带原项目历史/保护；原始历史和人工保护仍保留在原验证项目。示例编辑会真实保存，脚本绝不重置已有成果。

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
- 项目低频操作在右上 `…` 菜单。旧项目格式只能显式升级，打开不自动迁移。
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
