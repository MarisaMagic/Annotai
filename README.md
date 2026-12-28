# Annotai — 独立的 OpenCode 桌面开发环境

在 Windows 上开发基于 OpenCode 的图像标注应用。当前已实现可选开启的第一阶段框标注试用：原生画布、人工编辑与保护、持久化、COCO 和 Agent 工具接入。**状态为 IMPLEMENTED_WITH_ACCEPTANCE_GAP，不是整阶段验收通过**：真实自然语言 LLM 会话及随附后端工具注册验证仍阻塞，物理输入与性能也有未关闭项。五阶段产品愿景尚未全部实现。

[产品愿景与讨论记录](docs/product-vision.md) 汇总了使用场景、首版范围、验收原则和五个开发阶段。[第一阶段设计规格](docs/superpowers/specs/2026-12-27-annotai-first-annotation-design.md) 描述从自然语言委托到人工修正、保存和导出的试用流程。

## 基线

- 上游：<https://github.com/anomalyco/opencode>
- 固定版本：`v2.6.4`
- 上游提交：`a448ad5c1c124f63b3395a2099a9f19269282247`
- 桌面源码：`opencode/packages/desktop`（Rust + Rune）
- 私有后端：与桌面基线一致的 `2.6.4` CLI 副本
- 本地源码分支：`annotai/dev`

GitHub 仓库：<https://github.com/MarisaMagic/Annotai>。`annotai/dev` 保存启动、构建及验收脚本；`annotai/source` 保存基于上游的 Annotai 源码。外层通过 `opencode/` Git 子模块记录精确源码提交。当前没有 `main` 或单独名为 `dev` 的分支，后续同步方式见 [GitHub 工作流](docs/github-workflow.md)。

## 目录

```text
Annotai/
  opencode/          # Annotai 源码子模块，对应 annotai/source 分支
  scripts/           # 安装、编译、启动、停止及验收
  tests/             # 启动器隔离行为检查（不放进上游 desktop 工作区）
  docs/              # 产品讨论、实施记录和 GitHub 工作流
  .tools/            # 项目内 PowerShell/Bun/Rust，Git 忽略
  .runtime/          # 私有数据库、配置、认证、缓存，Git 忽略
  Start-Annotai.cmd
```

## 初始化

首次获取项目请递归克隆；GitHub 的 ZIP 下载不包含子模块源码：

```powershell
git clone --recurse-submodules --branch annotai/dev https://github.com/MarisaMagic/Annotai.git
cd Annotai
```

以下命令在当前目录执行，兼容 Windows PowerShell 5.1；如果克隆时没有初始化子模块，安装脚本会补齐：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/setup.ps1
```

没有 MSVC 和 Windows SDK 时，额外运行下面的命令。它会安装微软系统组件并可能触发 UAC；不会安装/替换 OpenCode：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/install-build-tools.ps1
```

工具下载均来自官方 HTTPS 地址。PowerShell、Bun 和 OpenCode 发布压缩包验证固定 SHA256；rustup 安装器验证官方校验文件。Bun 固定到 `1.4.4`，安装后检查版本。项目内工具不写入持久 PATH。

需要本机代理时，仅在执行安装/编译命令的终端设置，例如 `$env:HTTPS_PROXY='http://127.0.0.1:7897'`、`$env:HTTP_PROXY=$env:HTTPS_PROXY`。不需要修改 Git 全局设置；代理 URL 不要包含账户密码。

源码初始化会核对精确 Git 提交，已有开发分支必须以该提交为祖先。下载失败时明确报错，不使用未经验证的归档替代 Git 仓库。当前已通过官方仓库克隆成功，不依赖归档。

## 编译和启动

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/doctor.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev.ps1
```

也可双击 `Start-Annotai.cmd`。此入口只运行已经构建的桌面端，不在后台偷偷下载或编译。`scripts/dev.ps1 -Build` 可先构建再启动。

### 第一阶段标注试用（显式开启）

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/annotation.ps1 -Action Build
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev.ps1 -Annotation
```

首次还需上面的桌面构建。通过原生 **添加项目／打开项目** 选择工作区，在项目草稿页点 **开始标注当前项目**；已有会话可从右侧 `+` 或命令面板 **标注：打开图像标注工作台**进入。现有标注自动加载，没有则明确点击启用；不再在右侧另输项目目录。A方案操作与示例准备见[工作台试用](docs/annotation-workbench.md)。普通启动、双击入口和现有快捷方式**不默认开启标注**；缺少固定路径的 core 或插件时在启动后端前报错，不从 PATH 寻找替代品。浏览、手工编辑、重开和导出无需推理环境或模型登录。详见[完整试用与七场景验收状态](docs/annotation-first-trial.md)和[真实本地检测示例](docs/annotation-model-example.md)。

桌面必须从子模块固定源码重新构建，包含取消拖动的 host 修复；不要将旧二进制当作已验收版本。当前源码提交 `869885d14d` 仍只在本地，跨机器获取前须按[源码先发布顺序](docs/annotation-first-trial.md#构建与源码交付边界)获准发布两个仓库，本文不执行发布。

运行 `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/create-shortcut.ps1`，可在桌面创建带 Annotai 图标的快捷方式；它仍指向 `Start-Annotai.cmd`，保留完整的隔离环境。

启动器使用自己的 `127.0.0.1:28994` 服务，并显式向桌面传递 `--server`。该端口被占用时直接报错，可通过 `-Port 28996` 指定另一个端口。它不会连接已有服务，不会自动回退到官方服务。

### Ghostty / Zig 下载恢复

首次构建会自动准备固定版本的 Zig 和 Ghostty。部分代理下 Zig 自带下载器会返回 HTTP 400，而系统 curl 正常。出现这一明确错误后可执行：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/prepare-zig-cache.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build.ps1
```

该恢复脚本仅下载七个固定依赖，使用 Zig 导入本地源目录并逐项比对上游锁定的包哈希，不修改上游依赖声明、不跳过哈希检查。缓存仍位于 `.runtime` 内；运行时需保留可用的代理环境变量。

关闭 Annotai 桌面后，启动器会停止自己启动的后端。开发阶段强制关闭启动器可能留下私有后端，此时执行：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/stop.ps1
```

停止脚本会核对可执行路径和进程启动时间，拒绝终止被复用的 PID。不要使用正式版 `opencode service stop` 管理 Annotai。

## 只运行私有后端

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/serve.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/check-isolation.ps1 -RequireRunning
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/stop.ps1
```

私有 API 认证密码随机生成，保存在 `.runtime/state/server.password`，ACL 仅授权当前用户。不要打印、提交或分享该文件，也不要把密码写到命令行参数。

## 隔离边界

| 资源 | Annotai 策略 |
|---|---|
| 桌面设置、窗口、标签、草稿、引擎缓存 | `RUNE_DIRS_ROOT=.runtime/desktop` |
| Agent 配置 | `.runtime/config/opencode` |
| 会话、认证及数据库 | `.runtime/data/opencode`，数据库 `annotai.db` |
| 后台服务状态 | `.runtime/state` |
| 模型/工具缓存 | `.runtime/cache` |
| 临时文件 | `.runtime/temp` |
| 自动发现的用户 Skills/其他配置 | 运行时 HOME/USERPROFILE 指向 `.runtime/home` |
| 环境凭据 | 子进程使用允许列表，不继承当前 OpenCode 会话、API Key 或内联配置 |
| 桌面插件 Secret Store | `RUNE_CREDENTIALS=memory`，不访问共享 Windows Credential Manager |
| CLI | 只允许 `.runtime/bin/opencode.exe`，缺失时不查询 PATH |
| 服务 | 独立进程、回环地址、独立端口、独立随机密码 |
| 应用身份 | 构建期设置 `Annotai` / `ai.annotai.desktop` / `annotai://` |
| 更新 | 私有 CLI 配置 `update: disable`；桌面使用本地非打包构建，不接入官方安装流程 |

源码编译产物仍名为 `opencode-desktop.exe`，位于项目内 Cargo target 目录；这是为保持上游构建约定，并非本机正式版可执行文件。构建时注入独立窗口标题与应用身份，而不是仅靠重命名 exe 隔离。

首次启动应是空白配置，需要在 Annotai 内重新连接模型。可以使用同一个供应商账户，但不要复制正式版数据库。模型调用仍会消耗对应账户额度。

## 当前开发构建的限制

- 当前采用上游 `dev-fast` 轻量配置，主界面、Agent 客户端、文件面板及终端代码已构建；没有发送真实模型请求，首次调用前请自行配置供应商。
- Office 预览和性能监视器等默认可选功能没有启用，以减少首次编译开销。
- Windows 上游 debug 版的内置网页浏览器默认寻找 `127.0.0.1:47981` 的本地 CEF 引擎。当前没有编译/安装该可选引擎，因此内置网页浏览功能尚不可用；不影响已验收的主界面和私有 Agent 服务。后续可按 `opencode/packages/desktop/crates/browser-pane/README.md` 单独配置，不能通过关闭签名或完整性校验解决。
- 构建保留上游编译警告和 debug 性能/无障碍提示；未执行自动 `cargo fix` 修改上游。
- 应用图标、新会话像素字标和启动轮廓动画已改为 Annotai，支持亮暗主题；彩蛋入口位于最后一个 `i` 的方点。其他页面仍可能保留上游品牌；框标注需显式 `-Annotation` 开启，验收缺口见试用文档。

桌面插件通过 Secret Store 保存的秘密在当前阶段仅驻留 Annotai 进程内存，退出后不保留；这是为了避免上游固定的插件 Keyring 名称串用正式版凭据。后端模型登录仍保存在私有后端数据目录，可以正常持久化。

这是同一 Windows 账户下的应用/数据隔离，**不是安全沙箱**。Agent、插件或终端仍能在获得权限后访问该用户可读写的其他文件；显式打开同一项目也会使用该项目配置。机器级组织策略仍适用，不能将其当作隔离脚本要绕过的限制。

## 验收

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tests/isolation.tests.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File tests/setup.tests.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/check-isolation.ps1 -RequireRunning
```

隔离检查覆盖真实子进程环境、凭据排除、目录重定向、Windows 参数、初始化幂等、缺失 CLI/端口冲突及拒绝终止无关进程。安装检查验证源码祖先和基线幂等；`check-isolation.ps1` 还检查正在运行的私有服务、认证、监听范围、CLI 实际路径及正式版基线文件哈希。

标注回归与门禁使用 `tests/annotation/acceptance.ps1 -PythonPath '<已授权解释器绝对路径>'`，不安装依赖、不调用模型。默认即使纯测试全绿也返回 **3（ACCEPTANCE_BLOCKED）**并写 JSON；明确只要纯回归时用 `-Scope Regression`，其 **0 仅代表回归通过，不代表里程碑通过**。`-PlanOnly` 返回 3，不运行任何套件。原正式版 Dec19 基线与当前 service/config 已有历史差异；不要重置基线掩盖它，使用另存的只读同轮比较。详见试用文档。

`tests/runtime-acceptance.ps1` 仅用于首次空白私有后端，会临时创建并删除一条会话，不调用模型。`tests/lifecycle-acceptance.ps1` 必须在 Annotai 停止时运行，检查并发启动及旧启动器退出不会误关新服务。运行时检查会写入 `.runtime/verification`。

`docs/implementation-ledger.md` 记录开发环境的历史验收；标注试用的当前证据和限制见 `docs/annotation-first-trial.md`。历史“已关闭”记录不代表当前进程状态，勿为验收关闭用户窗口。

## 后续开发

所有 Cargo 和上游桌面脚本都从 `opencode/packages/desktop` 工作目录运行。按上游 `AGENTS.md` 约定，桌面工作区不增加自动化测试；用构建、运行和 guardrails 验证。外层启动器的行为检查与该工作区分离。

不要直接在普通 shell 运行未经隔离的上游 `dev:desktop`；始终使用这里的 `scripts/dev.ps1`。不要直接运行官方安装包来安装 Annotai，也不要让 Annotai 注册官方 `opencode://` Scheme。

上游许可证为 MIT，保留其许可证与第三方声明。桌面源码的 `upstream` 指向官方仓库，两个工作区的 `origin` 均指向 Annotai；源码必须显式推送到 `annotai/source`，然后提交外层的子模块指针。具体命令见 [GitHub 工作流](docs/github-workflow.md)。
